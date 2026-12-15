//! The C# walks a type's members by reflection. Rust has none, so the walk is over a table the type
//! gives: [`ForeignDiscoverable::members`], one [`HostMember`] per public property, field,
//! constructor and method, each with closures that do what `PropertyInfo.GetValue`,
//! `MethodInfo.Invoke` and the rest did. A generator (or a macro) writes the table; everything the C#
//! decides from it — what is supported, what is skipped, which overload is kept, a constructor as
//! `New` — is decided here the same way.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::{Rc, Weak};

use super::foreign::{HostObject, HostType, HostTypeCode, HostTyped};
use super::foreign_entry::ForeignEntry;
use super::foreign_registry::ForeignRegistry;
use super::host_functions::HostException;
use super::value::Value;

/// Reads a property or field: of the receiver, or with none for a static one (`PropertyInfo.GetValue`).
pub type HostGetter = Rc<dyn Fn(Option<&HostObject>) -> Result<Option<HostObject>, HostException>>;

/// Writes a property or field of the receiver (`PropertyInfo.SetValue`).
pub type HostSetter = Rc<dyn Fn(&HostObject, Option<HostObject>) -> Result<(), HostException>>;

/// Calls a method or constructor: on the receiver, or with none for a static one or a constructor
/// (`MethodBase.Invoke`), the arguments as the parameters' host types.
pub type HostInvoke = Rc<dyn Fn(Option<&HostObject>, Vec<Option<HostObject>>) -> Result<Option<HostObject>, HostException>>;

/// One parameter of a method or constructor (`ParameterInfo`).
#[derive(Clone)]
pub struct HostParameter {
    /// Its name, when it has one.
    pub name: Option<String>,

    /// What it takes.
    pub r#type: HostType,
}

/// One public member of a host type: what reflection would have found.
#[derive(Clone)]
pub enum HostMember {
    /// A property: `get`/`set` present when that accessor is public; `indexed` for an indexer (skipped).
    Property { name: String, r#type: HostType, is_static: bool, indexed: bool, get: Option<HostGetter>, set: Option<HostSetter> },

    /// An instance field: `set` absent when it is read-only (`IsInitOnly`).
    Field { name: String, r#type: HostType, get: HostGetter, set: Option<HostSetter> },

    /// A public constructor.
    Constructor { parameters: Vec<HostParameter>, call: HostInvoke },

    /// A public method; `is_special_name` and `is_generic` say what reflection's flags would (both are skipped).
    Method {
        name: String,
        is_static: bool,
        is_special_name: bool,
        is_generic: bool,
        returns: HostType,
        parameters: Vec<HostParameter>,
        call: HostInvoke,
    },
}

/// A host type that can say what it has: the table [`ForeignDiscovery::add_all_of`] registers.
pub trait ForeignDiscoverable: HostTyped {
    /// Every public member, in the order reflection would list them.
    fn members() -> Vec<HostMember>;
}

/// Registering everything a host type has, by looking.
///
/// **Where this may run.** Anywhere: the C# version reflects, so it is for the editor and the step
/// that prepares a build, and its output is printed as host code for the device. Here the "looking" is
/// over a table the type already gives, so the live walk and the generated code are the same thing;
/// the rules for what crosses are kept, so both describe one API.
///
/// Calls go through the table's closures, converting each argument and result as the registry does.
pub struct ForeignDiscovery;

impl ForeignDiscovery {
    /// Registers a type and everything public on it: `members` its table, `name` what a script calls
    /// it (null: the host's name), `module` which ASL module (null: the host namespace). The entry, so
    /// anything discovery got wrong can be added to by hand.
    pub fn add_all(
        registry: &Rc<ForeignRegistry>,
        r#type: HostType,
        members: Vec<HostMember>,
        name: Option<&str>,
        module: Option<&str>,
    ) -> Rc<RefCell<ForeignEntry>> {
        let entry = registry.add_type(r#type.clone(), name, module);
        {
            let mut adding = entry.borrow_mut();

            for member in &members {
                let HostMember::Property { name, r#type: property, is_static: false, indexed, get, set } = member else { continue };
                if *indexed || !ForeignDiscovery::supported_in(registry, property) {
                    continue;
                }

                if let Some(get) = get {
                    let (get, registry) = (get.clone(), Rc::downgrade(registry));
                    adding.get(name, property.clone(), move |this| Ok(held(&registry)?.registry_from(get(Some(this))?)));
                }

                if let Some(set) = set {
                    let (set, registry, wanted) = (set.clone(), Rc::downgrade(registry), property.clone());
                    adding.set(name, property.clone(), move |this, v| set(this, held(&registry)?.to(&v, &wanted)));
                }
            }

            for member in &members {
                let HostMember::Field { name, r#type: field, get, set } = member else { continue };
                if !ForeignDiscovery::supported_in(registry, field) {
                    continue;
                }

                let (read, from) = (get.clone(), Rc::downgrade(registry));
                adding.get(name, field.clone(), move |this| Ok(held(&from)?.registry_from(read(Some(this))?)));
                if let Some(set) = set {
                    let (write, to, wanted) = (set.clone(), Rc::downgrade(registry), field.clone());
                    adding.set(name, field.clone(), move |this, v| write(this, held(&to)?.to(&v, &wanted)));
                }
            }

            // A static property reads like a method to a script, because a script has no way to say
            // `Type.Thing` without calling something.
            for member in &members {
                let HostMember::Property { name, r#type: property, is_static: true, get: Some(get), .. } = member else { continue };
                if !ForeignDiscovery::supported_in(registry, property) {
                    continue;
                }

                let (read, from) = (get.clone(), Rc::downgrade(registry));
                adding.r#static(name, property.clone(), Vec::new(), move |_| Ok(held(&from)?.registry_from(read(None)?)), &[]);
            }

            // A constructor becomes a static called `New`. `new Vector3(...)` in a script would
            // allocate one of the script's own objects, which is not what the host has; asking the host
            // to make it is both honest and the only thing that can work.
            let mut built = HashSet::new();
            for member in &members {
                let HostMember::Constructor { parameters, call } = member else { continue };
                if parameters.iter().any(|p| !ForeignDiscovery::supported_in(registry, &p.r#type)) || !built.insert(parameters.len()) {
                    continue;
                }

                let takes: Vec<HostType> = parameters.iter().map(|p| p.r#type.clone()).collect();
                let names: Vec<&str> = parameters.iter().map(|p| p.name.as_deref().unwrap_or("a")).collect();
                let (call, registry_in, wanted) = (call.clone(), Rc::downgrade(registry), takes.clone());
                adding.r#static(
                    "New",
                    r#type.clone(),
                    takes,
                    move |a| {
                        let registry = held(&registry_in)?;
                        Ok(registry.registry_from(call(None, ForeignDiscovery::unpack(&registry, a, &wanted))?))
                    },
                    &names,
                );
            }

            // Two methods of one name taking the same number of arguments are one binding, and there is
            // no honest way to choose between them here — the first is kept and the other is left for
            // whoever registers it by hand under a name of its own.
            let mut taken = HashSet::new();
            for member in &members {
                let HostMember::Method { name, is_static, is_special_name, is_generic, returns, parameters, call } = member else { continue };
                if *is_special_name || *is_generic {
                    continue;
                }

                if !ForeignDiscovery::supported_in(registry, returns) || parameters.iter().any(|p| !ForeignDiscovery::supported_in(registry, &p.r#type)) {
                    continue;
                }

                let takes: Vec<HostType> = parameters.iter().map(|p| p.r#type.clone()).collect();
                let names: Vec<&str> = parameters.iter().map(|p| p.name.as_deref().unwrap_or("a")).collect();
                let arity = takes.len() + if *is_static { 0 } else { 1 };
                if !taken.insert((name.clone(), arity)) {
                    continue;
                }

                let (called, registry_in, wanted) = (call.clone(), Rc::downgrade(registry), takes.clone());
                if *is_static {
                    adding.r#static(
                        name,
                        returns.clone(),
                        takes,
                        move |a| {
                            let registry = held(&registry_in)?;
                            Ok(registry.registry_from(called(None, ForeignDiscovery::unpack(&registry, a, &wanted))?))
                        },
                        &names,
                    );
                } else {
                    adding.method(
                        name,
                        returns.clone(),
                        takes,
                        move |this, a| {
                            let registry = held(&registry_in)?;
                            Ok(registry.registry_from(called(Some(this), ForeignDiscovery::unpack(&registry, a, &wanted))?))
                        },
                        &names,
                    );
                }
            }
        }

        entry
    }

    /// Registers a type and everything public on it, from the table it gives.
    pub fn add_all_of<T: ForeignDiscoverable>(registry: &Rc<ForeignRegistry>, name: Option<&str>, module: Option<&str>) -> Rc<RefCell<ForeignEntry>> {
        ForeignDiscovery::add_all(registry, T::host_type(), T::members(), name, module)
    }

    /// Whether a script can be given one of these at all.
    ///
    /// A value type that is not a number is out, for the reason the registry gives: held by
    /// reference its setters would write to a copy. `void` is in, because a method may return
    /// nothing. Anything else is an object, which a script can hold and hand back whether or not
    /// anybody registered it.
    fn supported_in(registry: &ForeignRegistry, r#type: &HostType) -> bool {
        registry.mirrors(r#type)
            || r#type.element_type().is_some_and(|element| ForeignDiscovery::supported_in(registry, element))
            || ForeignDiscovery::supported(r#type)
    }

    fn supported(r#type: &HostType) -> bool {
        r#type.is_void()
            || r#type.code() == HostTypeCode::String
            || r#type.is_enum()
            || !r#type.is_value_type()
            || !matches!(r#type.code(), HostTypeCode::Object | HostTypeCode::DateTime | HostTypeCode::Decimal)
    }

    fn unpack(registry: &ForeignRegistry, arguments: &[Value], wanted: &[HostType]) -> Vec<Option<HostObject>> {
        wanted
            .iter()
            .enumerate()
            .map(|(i, r#type)| registry.to(arguments.get(i).unwrap_or(&Value::default()), r#type))
            .collect()
    }
}

// The registry a member's closure converts through: held weakly, since the registry holds the closure
fn held(registry: &Weak<ForeignRegistry>) -> Result<Rc<ForeignRegistry>, HostException> {
    registry.upgrade().ok_or_else(|| HostException::invalid_operation("the registry this member was discovered into is gone"))
}

impl ForeignRegistry {
    // `registry.From(x)` on what a table's closure gave back
    fn registry_from(&self, value: Option<HostObject>) -> Value {
        self.from(value.as_ref())
    }
}
