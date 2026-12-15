module System
{
    /**
     * A field of a type, as reflection reads it.
     *
     * A field of a type: its name, its type, the type that declares it, and its value read or written on an object by
     * name. `typeof(Mob).getFields()` gives them, a public instance field or a static one.
     */
    public class FieldInfo
    {
        /** Its name. */
        public name: string;

        /** The type it holds. */
        public fieldType: Type;

        /** The type it was read from. */
        public declaringType: Type;

        /** Whether it belongs to the type rather than to each object. */
        public isStatic: bool;

        /**
         * @param name Its name.
         * @param fieldType The type it holds.
         * @param declaringType The type it was read from.
         * @param isStatic Whether it belongs to the type.
         */
        public FieldInfo(name: string, fieldType: Type, declaringType: Type, isStatic: bool)
        {
            self.name = name;
            self.fieldType = fieldType;
            self.declaringType = declaringType;
            self.isStatic = isStatic;
        }

        /**
         * Its value on an object.
         *
         * @param target The object (null for a static field).
         * @returns What the field holds there.
         */
        public function getValue(target: any): any
        {
            return self.isStatic ? Types.staticValue(self.declaringType, self.name) : target[self.name];
        }

        /**
         * Writes its value on an object.
         *
         * @param target The object (null for a static field).
         * @param value What to put there.
         */
        public function setValue(target: any, value: any): void
        {
            if (self.isStatic) { Types.setStaticValue(self.declaringType, self.name, value); }
            else { target[self.name] = value; }
        }

        /**
         * The attributes written on it, made as their constructors make them.
         *
         * @returns Each attribute, in the order written.
         */
        public function getAttributes(): Attribute[] { return Types.attributesOf(self.declaringType, self.name); }

        /**
         * Its attribute of a type, or null.
         *
         * @returns The first attribute of that type.
         * @example
         * const tag = typeof(Mob).getField("speed")!.getAttribute<Tag>();
         */
        public function getAttribute<T extends Attribute>(): T? { return Types.firstOf<T>(self.getAttributes()); }

        public override function toString(): string { return $"{self.fieldType.name} {self.name}"; }
    }

    /**
     * A property of a type, as reflection reads it.
     *
     * A property of a type (`hp: int { get; set; }`): its name, its type, whether it can be read and written, and its
     * value on an object by name.
     */
    public class PropertyInfo
    {
        /** Its name. */
        public name: string;

        /** The type it gives. */
        public propertyType: Type;

        /** The type it was read from. */
        public declaringType: Type;

        /** Whether it belongs to the type rather than to each object. */
        public isStatic: bool;

        /** Whether it has a getter. */
        public canRead: bool;

        /** Whether it has a setter. */
        public canWrite: bool;

        /**
         * @param name Its name.
         * @param propertyType The type it gives.
         * @param declaringType The type it was read from.
         * @param flags What it is: `Types.staticFlag`, `Types.readFlag`, `Types.writeFlag`.
         */
        public PropertyInfo(name: string, propertyType: Type, declaringType: Type, flags: int)
        {
            self.name = name;
            self.propertyType = propertyType;
            self.declaringType = declaringType;
            self.isStatic = (flags & Types.staticFlag) != 0;
            self.canRead = (flags & Types.readFlag) != 0;
            self.canWrite = (flags & Types.writeFlag) != 0;
        }

        /**
         * Its value on an object, as its getter gives it.
         *
         * @param target The object (null for a static property).
         * @returns What the getter gives.
         */
        public function getValue(target: any): any
        {
            return self.isStatic ? Types.staticValue(self.declaringType, self.name) : target[self.name];
        }

        /**
         * Gives its setter a value on an object.
         *
         * @param target The object (null for a static property).
         * @param value What to set.
         */
        public function setValue(target: any, value: any): void
        {
            if (self.isStatic) { Types.setStaticValue(self.declaringType, self.name, value); }
            else { target[self.name] = value; }
        }

        /**
         * The attributes written on it, made as their constructors make them.
         *
         * @returns Each attribute, in the order written.
         */
        public function getAttributes(): Attribute[] { return Types.attributesOf(self.declaringType, self.name); }

        /**
         * Its attribute of a type, or null.
         *
         * @returns The first attribute of that type.
         * @example
         * const tag = typeof(Mob).getField("speed")!.getAttribute<Tag>();
         */
        public function getAttribute<T extends Attribute>(): T? { return Types.firstOf<T>(self.getAttributes()); }

        public override function toString(): string { return $"{self.propertyType.name} {self.name}"; }
    }

    /**
     * A method of a type, as reflection reads it.
     *
     * A method of a type: its name, what it returns, its parameters, and a call to it on an object by name.
     */
    public class MethodInfo
    {
        /** Its name. */
        public name: string;

        /** What it returns (`void` for nothing). */
        public returnType: Type;

        /** Its parameters' names, in order. */
        public parameterNames: string[];

        /** Its parameters' types, in order. */
        public parameterTypes: Type[];

        /** The type it was read from. */
        public declaringType: Type;

        /** Whether it belongs to the type rather than to each object. */
        public isStatic: bool;

        /**
         * @param name Its name.
         * @param returnType What it returns.
         * @param declaringType The type it was read from.
         * @param isStatic Whether it belongs to the type.
         */
        public MethodInfo(name: string, returnType: Type, declaringType: Type, isStatic: bool)
        {
            self.name = name;
            self.returnType = returnType;
            self.declaringType = declaringType;
            self.isStatic = isStatic;
            self.parameterNames = Types.parameterNames(declaringType, name);
            self.parameterTypes = Types.parameterTypes(declaringType, name);
        }

        /**
         * Calls it on an object (a static one on none: `target` is not read).
         *
         * @param target The object (null for a static method).
         * @param arguments Its arguments, in order.
         * @returns What it returned (null for nothing).
         * @example
         * typeof(Mob).getMethod("heal")!.invoke(mob, 5)
         */
        public function invoke(target: any, ...arguments: any[]): any
        {
            if (self.isStatic) { return Types.invokeStatic(self.declaringType, self.name, arguments); }
            return Types.invoke(target, self.name, arguments);
        }

        /**
         * The attributes written on it, made as their constructors make them.
         *
         * @returns Each attribute, in the order written.
         */
        public function getAttributes(): Attribute[] { return Types.attributesOf(self.declaringType, self.name); }

        /**
         * Its attribute of a type, or null.
         *
         * @returns The first attribute of that type.
         * @example
         * const tag = typeof(Mob).getField("speed")!.getAttribute<Tag>();
         */
        public function getAttribute<T extends Attribute>(): T? { return Types.firstOf<T>(self.getAttributes()); }

        /**
         * The attributes written on one of its parameters, made as their constructors make them.
         *
         * @param index Which parameter, from 0.
         * @returns Each attribute, in the order written.
         * @example
         * typeof(Mob).getMethod("heal")!.getParameterAttributes(0)
         */
        public function getParameterAttributes(index: int): Attribute[] { return Types.attributesOf(self.declaringType, $"{self.name}${index}"); }

        /**
         * A parameter's attribute of a type, or null.
         *
         * @param index Which parameter, from 0.
         * @returns The first attribute of that type.
         */
        public function getParameterAttribute<T extends Attribute>(index: int): T? { return Types.firstOf<T>(self.getParameterAttributes(index)); }

        public override function toString(): string { return $"{self.returnType.name} {self.name}({self.parameterNames.join(", ")})"; }
    }

    /**
     * Reflection: what a type has, read while the program runs.
     *
     * What a `Type` has beyond its name, as C#'s reflection reads it: `typeof(Mob).getFields()` is
     * `Types.getFields(typeof(Mob))`, as `text.padStart(3)` is `Texts.padStart(text, 3)`. The public members only, the
     * inherited ones too; a type the program never uses has none.
     */
    public static class Types
    {
        /** A member that belongs to the type. */
        public const staticFlag: int = 1;

        /** A property with a getter. */
        public const readFlag: int = 2;

        /** A property with a setter. */
        public const writeFlag: int = 4;

        private const fieldKind: int = 0;
        private const propertyKind: int = 1;
        private const methodKind: int = 2;

        /**
         * Its public fields.
         *
         * @param type The type.
         * @returns Each field, the inherited ones last.
         * @example
         * foreach (const field in typeof(Mob).getFields()) { print(field.name); }
         */
        public static function getFields(type: Type): FieldInfo[]
        {
            const names = Types.memberNames(type, Types.fieldKind);
            const fields = new FieldInfo[names.length];
            for (let i = 0; i < names.length; i++)
            {
                const flags = Types.memberFlags(type, Types.fieldKind, names[i]);
                fields[i] = new FieldInfo(names[i], Types.memberType(type, Types.fieldKind, names[i]), type, (flags & Types.staticFlag) != 0);
            }

            return fields;
        }

        /**
         * Its public field of a name, or null.
         *
         * @param type The type.
         * @param name The field's name.
         * @returns The field.
         */
        public static function getField(type: Type, name: string): FieldInfo?
        {
            foreach (const field in Types.getFields(type))
            {
                if (field.name == name) { return field; }
            }

            return null;
        }

        /**
         * Its public properties.
         *
         * @param type The type.
         * @returns Each property, the inherited ones last.
         */
        public static function getProperties(type: Type): PropertyInfo[]
        {
            const names = Types.memberNames(type, Types.propertyKind);
            const properties = new PropertyInfo[names.length];
            for (let i = 0; i < names.length; i++)
            {
                const flags = Types.memberFlags(type, Types.propertyKind, names[i]);
                properties[i] = new PropertyInfo(names[i], Types.memberType(type, Types.propertyKind, names[i]), type, flags);
            }

            return properties;
        }

        /**
         * Its public property of a name, or null.
         *
         * @param type The type.
         * @param name The property's name.
         * @returns The property.
         */
        public static function getProperty(type: Type, name: string): PropertyInfo?
        {
            foreach (const property in Types.getProperties(type))
            {
                if (property.name == name) { return property; }
            }

            return null;
        }

        /**
         * Its public methods (not its constructors, operators or property accessors).
         *
         * @param type The type.
         * @returns Each method, the inherited ones last; of overloads, the first written.
         */
        public static function getMethods(type: Type): MethodInfo[]
        {
            const names = Types.memberNames(type, Types.methodKind);
            const methods = new MethodInfo[names.length];
            for (let i = 0; i < names.length; i++)
            {
                const flags = Types.memberFlags(type, Types.methodKind, names[i]);
                methods[i] = new MethodInfo(names[i], Types.memberType(type, Types.methodKind, names[i]), type, (flags & Types.staticFlag) != 0);
            }

            return methods;
        }

        /**
         * Its public method of a name, or null.
         *
         * @param type The type.
         * @param name The method's name.
         * @returns The method.
         */
        public static function getMethod(type: Type, name: string): MethodInfo?
        {
            foreach (const method in Types.getMethods(type))
            {
                if (method.name == name) { return method; }
            }

            return null;
        }

        /**
         * The attributes written on the type, made as their constructors make them.
         *
         * @param type The type.
         * @returns Each attribute, in the order written.
         * @example
         * const all = typeof(Mob).getAttributes();
         */
        public static function getAttributes(type: Type): Attribute[] { return Types.attributesOf(type, ""); }

        /**
         * Its attribute of a type, or null.
         *
         * @param type The type.
         * @returns The first attribute of that type.
         * @example
         * const tag = typeof(Mob).getAttribute<Tag>();
         */
        public static function getAttribute<T extends Attribute>(type: Type): T? { return Types.firstOf<T>(Types.getAttributes(type)); }

        /**
         * Whether an attribute of a type is written on it.
         *
         * @param type The type.
         * @returns Whether it is.
         */
        public static function hasAttribute<T extends Attribute>(type: Type): bool { return Types.firstOf<T>(Types.getAttributes(type)) != null; }

        /**
         * The class it extends, or null.
         *
         * @param type The type.
         * @returns Its base class.
         */
        public static function getBaseType(type: Type): Type? { return Types.baseTypeOf(type); }

        /**
         * The interfaces it implements, its own and its bases'.
         *
         * @param type The type.
         * @returns Each interface.
         */
        public static function getInterfaces(type: Type): Type[] { return Types.interfacesOf(type); }

        /**
         * Whether a value of one type can be held where the other is asked for: the same type, a base or an interface.
         *
         * @param type The type asked for.
         * @param other The type given.
         * @returns Whether it can.
         */
        public static function isAssignableFrom(type: Type, other: Type): bool
        {
            if (type == other) { return true; }
            foreach (const contract in Types.interfacesOf(other))
            {
                if (contract == type) { return true; }
            }

            const parent = Types.baseTypeOf(other);
            return parent != null && Types.isAssignableFrom(type, parent);
        }

        /**
         * The program's classes that can be made: not abstract, static or generic. C#'s `Assembly.GetTypes()`, for
         * what a program finds by itself (its commands, its plugins).
         *
         * @returns Each class.
         */
        public static function getClasses(): Type[] { return Types.classesMade(); }

        /**
         * The program's classes that can be held where a type is asked for: what extends a class or implements an
         * interface (not the type itself).
         *
         * @param type The base class or the interface.
         * @returns Each class.
         * @example
         * foreach (const plugin in typeof(IPlugin).getImplementations()) { Types.createInstance<IPlugin>(plugin).start(); }
         */
        public static function getImplementations(type: Type): Type[]
        {
            const classes = Types.classesMade();
            let count = 0;
            foreach (const found in classes)
            {
                if (found != type && Types.isAssignableFrom(type, found)) { count++; }
            }

            const implementations = new Type[count];
            let at = 0;
            foreach (const found in classes)
            {
                if (found != type && Types.isAssignableFrom(type, found)) { implementations[at] = found; at++; }
            }

            return implementations;
        }

        /**
         * An object of a class, made by its public constructor taking as many arguments, as `new` makes it. C#'s
         * `Activator.CreateInstance<T>`: an error when the class cannot be made (abstract, static, generic, or no
         * constructor takes as many) or is no `T`.
         *
         * @param type The class.
         * @param arguments The constructor's arguments.
         * @returns The object.
         * @example
         * const mob = Types.createInstance<Mob>(typeof(Zombie), "zed", 20);
         */
        public static function createInstance<T>(type: Type, ...arguments: any[]): T { return (T)Types.created(type, arguments); }

        // The first attribute of a type in a list, or null
        internal static function firstOf<T extends Attribute>(attributes: Attribute[]): T?
        {
            foreach (const made in attributes)
            {
                if (made is T found) { return found; }
            }

            return null;
        }

        // ---- the natives ----------------------------------------------------------------------------------

        // The public members of a kind, by name: declared first, then inherited
        private extern static function memberNames(type: Type, kind: int): string[];

        // A member's type: a field's, a property's, what a method returns
        private extern static function memberType(type: Type, kind: int, name: string): Type;

        // What a member is: staticFlag, readFlag, writeFlag
        private extern static function memberFlags(type: Type, kind: int, name: string): int;

        // A method's parameters' names
        internal extern static function parameterNames(type: Type, method: string): string[];

        // A method's parameters' types
        internal extern static function parameterTypes(type: Type, method: string): Type[];

        // What a declaration's attributes make: the type's ("") or its member's; none when nothing is written on it
        internal static function attributesOf(type: Type, member: string): Attribute[]
        {
            const made = Types.attributesMade(type, member);
            return made == null ? new Attribute[0] : made;
        }

        // What its `$attributes` function makes, null when it has none
        private extern static function attributesMade(type: Type, member: string): Attribute[]?;

        // A method called on an object by its name
        internal extern static function invoke(target: any, name: string, arguments: any[]): any;

        // The program's classes reflection can make
        private extern static function classesMade(): Type[];

        // An object of a class made by its constructor taking as many arguments (an error when none does)
        private extern static function created(type: Type, arguments: any[]): any;

        // A public static method of a name taking as many arguments
        internal extern static function invokeStatic(type: Type, name: string, arguments: any[]): any;

        private extern static function baseTypeOf(type: Type): Type?;

        private extern static function interfacesOf(type: Type): Type[];

        // A static field's or property's value
        internal extern static function staticValue(type: Type, name: string): any;

        // Writes a static field or gives a static property's setter a value
        internal extern static function setStaticValue(type: Type, name: string, value: any): void;

    }
}
