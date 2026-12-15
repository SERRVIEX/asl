use std::collections::HashSet;
use std::rc::{Rc, Weak};

use super::foreign::{HostObject, HostType};
use super::foreign_registry::ForeignRegistry;
use super::host_functions::{HostException, HostFunction, HostFunctions};
use super::script_foreign::ScriptForeign;
use super::value::Value;

/// One host type's members, as a script sees them and as the host performs them.
pub struct ForeignEntry {
    registry: Weak<ForeignRegistry>,
    members: Vec<Member>,
    target: HostType,
    name: String,
    module: String,
}

impl ForeignEntry {
    /// The host type.
    pub fn target(&self) -> &HostType {
        &self.target
    }

    /// What a script calls it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Which ASL module it is declared in.
    pub fn module(&self) -> &str {
        &self.module
    }

    /// What the script sees it as: a class, or an interface.
    ///
    /// Read from the type rather than asked for, because the type already knows and a second place to
    /// say it is a second place to say it wrong. Reading a flag is not reflection over members, so it
    /// costs nothing ahead of time.
    pub fn kind(&self) -> &'static str {
        if self.target.is_interface() {
            "interface"
        } else {
            "class"
        }
    }

    /// What a script sees it deriving from, or null when nothing it can see.
    ///
    /// **Read from the type, like [`kind`](ForeignEntry::kind), and for the same reason.** The host type already
    /// knows what it derives from; asking whoever registers it to say so again is a second place to get
    /// it wrong. Bases that were never registered are skipped rather than named, because a script
    /// cannot see them — a control whose base is internal still derives from `Widget` as far as
    /// anybody scripting is concerned, and that is the honest thing to write.
    pub fn base(&self) -> Option<String> {
        let registry = self.registry.upgrade()?;
        let mut at = self.target.base_type();
        while let Some(current) = at {
            if let Some(named) = registry.names(current) {
                return Some(named);
            }

            at = current.base_type();
        }

        None
    }

    pub(crate) fn new(registry: Weak<ForeignRegistry>, target: HostType, name: String, module: String) -> ForeignEntry {
        ForeignEntry { registry, members: Vec::new(), target, name, module }
    }

    /// A property a script can read: `type` what it is, `read` what reading it does. This, so members chain.
    pub fn get(&mut self, member: &str, r#type: HostType, read: impl Fn(&HostObject) -> Result<Value, HostException> + 'static) -> &mut Self {
        // One argument, the receiver — the setter of the same property takes two, which is the only
        // thing telling them apart.
        let name = member.to_string();
        let mut made = Member::new(member, r#type, Vec::new(), 1, Rc::new(move |_, a| read(&ForeignEntry::self_(a, &name)?)));
        made.is_property = true;
        self.members.push(made);
        self
    }

    /// A property a script can write: `type` what it is, `write` what writing it does.
    pub fn set(&mut self, member: &str, r#type: HostType, write: impl Fn(&HostObject, Value) -> Result<(), HostException> + 'static) -> &mut Self {
        let name = member.to_string();
        let mut made = Member::new(
            member,
            r#type.clone(),
            vec![r#type],
            2,
            Rc::new(move |_, a| {
                write(&ForeignEntry::self_(a, &name)?, ForeignEntry::at(a, 1))?;
                Ok(Value::default())
            }),
        );
        made.is_property = true;
        made.is_setter = true;
        self.members.push(made);
        self
    }

    /// A method called on an instance: `returns` what it hands back, `takes` what it takes, `body` what it does.
    ///
    /// `names`: what the parameters are called. Only the generated declaration reads them, and that is
    /// what somebody writing a script against this will be looking at.
    pub fn method(
        &mut self,
        member: &str,
        returns: HostType,
        takes: Vec<HostType>,
        body: impl Fn(&HostObject, &[Value]) -> Result<Value, HostException> + 'static,
        names: &[&str],
    ) -> &mut Self {
        let name = member.to_string();
        let arity = takes.len() as i32 + 1;
        let mut made = Member::new(member, returns, takes, arity, Rc::new(move |_, a| body(&ForeignEntry::self_(a, &name)?, &a[1.min(a.len())..])));
        made.names = names.iter().map(|n| n.to_string()).collect();
        self.members.push(made);
        self
    }

    /// A method called on the type: `returns` what it hands back, `takes` what it takes, `body` what it
    /// does, `names` what the parameters are called, for the generated declaration.
    pub fn r#static(
        &mut self,
        member: &str,
        returns: HostType,
        takes: Vec<HostType>,
        body: impl Fn(&[Value]) -> Result<Value, HostException> + 'static,
        names: &[&str],
    ) -> &mut Self {
        let arity = takes.len() as i32;
        let mut made = Member::new(member, returns, takes, arity, Rc::new(move |_, a| body(a)));
        made.is_static = true;
        made.names = names.iter().map(|n| n.to_string()).collect();
        self.members.push(made);
        self
    }

    pub(crate) fn bind_to(&self, host: &HostFunctions) {
        let qualified = format!("{}.{}", self.module, self.name);
        for member in &self.members {
            host.bind_arity(&format!("{}.{}", qualified, member.name), member.arity, member.body.clone());
        }
    }

    pub(crate) fn declare(&self, registry: &ForeignRegistry, text: &mut String) {
        text.push_str("    public ");
        text.push_str(self.kind());
        text.push(' ');
        text.push_str(&self.name);

        // Inheritance, so a script may hand a Label to something that takes a Widget. Without this the
        // registrations would say two types are unrelated when the host knows they are not, and every
        // call taking a base would be refused at compile time.
        if let Some(based) = self.base() {
            text.push_str(" extends ");
            text.push_str(&based);
        }

        text.push_str("\n    {\n");

        // A property is one declaration however many accessors it has, so the getters lead and a
        // setter of the same name folds into the one already written.
        let mut written: HashSet<&str> = HashSet::new();
        for member in self.members.iter().filter(|m| m.is_property && !m.is_setter) {
            let settable = self.members.iter().any(|m| m.is_setter && m.name == member.name);
            text.push_str("        public extern ");
            text.push_str(&member.name);
            text.push_str(": ");
            text.push_str(&registry.spell(&member.returns));
            text.push_str(" { public get;");
            if settable {
                text.push_str(" public set;");
            }

            text.push_str(" }\n");
            written.insert(&member.name);
        }

        for member in &self.members {
            if member.is_setter || written.contains(member.name.as_str()) {
                continue;
            }

            text.push_str("        public extern ");
            if member.is_static {
                text.push_str("static ");
            }

            text.push_str("function ");
            text.push_str(&member.name);
            text.push('(');

            for (i, taken) in member.takes.iter().enumerate() {
                if i > 0 {
                    text.push_str(", ");
                }

                match member.names.get(i) {
                    Some(name) => text.push_str(name),
                    None => text.push_str(&format!("a{}", i)),
                }

                text.push_str(": ");
                text.push_str(&registry.spell(taken));
            }

            text.push_str("): ");
            text.push_str(&registry.spell(&member.returns));
            text.push_str(";\n");
        }

        text.push_str("    }\n\n");
    }

    // The object a member is used on: through a null it is the script's NullReferenceException, as a script object's is
    fn self_(arguments: &[Value], member: &str) -> Result<HostObject, HostException> {
        arguments
            .first()
            .and_then(Value::object)
            .and_then(|object| object.downcast::<ScriptForeign>())
            .map(|foreign| foreign.target().clone())
            .ok_or_else(|| HostException::null_reference(format!("'{}' was used through a null", member)))
    }

    fn at(arguments: &[Value], index: i32) -> Value {
        if (index as u32 as usize) < arguments.len() {
            arguments[index as usize].clone()
        } else {
            Value::default()
        }
    }
}

struct Member {
    name: String,
    returns: HostType,
    takes: Vec<HostType>,
    arity: i32,
    body: HostFunction,
    is_static: bool,
    is_setter: bool,
    is_property: bool,
    names: Vec<String>,
}

impl Member {
    fn new(name: &str, returns: HostType, takes: Vec<HostType>, arity: i32, body: HostFunction) -> Member {
        Member { name: name.to_string(), returns, takes, arity, body, is_static: false, is_setter: false, is_property: false, names: Vec::new() }
    }
}
