# Attributes and reflection

## Attributes

<!-- keywords: attribute, @ -->

An attribute is a class that extends `Attribute`. It is written with `@` before a declaration, and the program can read
it while it runs:

```asl
import { Debug } from System.Diagnostics;
import { Attribute } from System;

class Tag extends Attribute
{
    public name: string;
    public weight = 1;
    public Tag(name: string) { self.name = name; }
}

@Tag("mob", weight: 2)
class Mob
{
    @Tag("health") public hp = 10;

    public function heal(@Tag("amount") amount: int): void { self.hp += amount; }
}

const tag = typeof(Mob).getAttribute<Tag>()!;
Debug.log(tag.name);      // mob
Debug.log(tag.weight);    // 2
```

`@Tag("mob", weight: 2)` is made as `new Tag("mob") { weight = 2 }` would be: the arguments without a name go to a
constructor, the named ones to fields. An attribute can be written on:

- a type;
- a field, a property or a method;
- a parameter, a lambda's too;
- an enum member.

The compiler checks each attribute as it checks a call:

| Error | When |
|---|---|
| ASL319 | The name is not a class that extends `Attribute`. |
| ASL429 | No constructor of the class takes the arguments. |
| ASL453 | An argument is not a constant: a literal, a `const`, an enum member or a `typeof`. |

```asl error
class Plain { }

@Plain
class Mob { }   // error ASL319
```

### Attributes the compiler acts on

<!-- keywords: @Obsolete, @Inline, @Sequential -->

| Attribute | What it does |
|---|---|
| `@Obsolete` or `@Obsolete("use run")` | Each use of the declaration is a warning (ASL813), with the text. |
| `@Inline` | A call to the method is replaced by its body. |
| `@Sequential` | A struct's fields are laid out in the order written: see [Structs](#structs--field-order). |

`@Inline` applies to a method whose body is one `return <expression>;`. The call is replaced by the expression; the
receiver and the arguments are still worked out once each, in order:

```asl
import { Debug } from System.Diagnostics;
import { Inline, Obsolete } from System;

class Range
{
    @Inline
    public static function clamp(v: int, lo: int, hi: int): int
    {
        return v < lo ? lo : (v > hi ? hi : v);
    }

    @Obsolete("use clamp")
    public static function limit(v: int): int { return Range.clamp(v, 0, 12); }
}

Debug.log(Range.clamp(15, 0, 12));   // 12
Debug.log(Range.clamp(-3, 0, 12));   // 0
```

`@Inline` is a request. Where replacing the call would change what the program means, the method is called as usual,
with no error:

- a virtual, abstract or overriding method, or an interface's;
- an instance method of a struct;
- a generic method, or a method of a generic type;
- an async method or an iterator;
- a method that takes `ref`, `out`, `in` or the rest;
- a body that makes a function, uses `super` or awaits;
- a method that calls itself: the outer call is replaced, the inner one stays a call.

## Types as values

<!-- keywords: Type, typeof, getType -->

`typeof(T)` gives the `Type` of a type, and `value.getType()` the type of what a value holds:

```asl
import { Debug } from System.Diagnostics;

class Mob { }
struct Vec { public x: int; }
enum Mood { Calm }

Debug.log(typeof(int).isPrimitive);       // true
Debug.log(typeof(Mob).isClass);           // true
Debug.log(typeof(Vec).isStruct);          // true
Debug.log(typeof(Mood).isEnum);           // true
Debug.log([1, 2].getType().isArray);      // true
Debug.log(new Mob().getType().name);      // Mob
Debug.log(typeof(Mob) == new Mob().getType());   // true
```

| Field | Value |
|---|---|
| `name`, `qualifiedName` | Its name, alone and with its module. |
| `isClass`, `isStruct`, `isEnum`, `isInterface`, `isArray` | What kind of type it is. |
| `isPrimitive`, `isValueType`, `isGeneric` | More about its kind. |

## Reflection

<!-- keywords: reflection, getFields, getMethod, invoke -->

A `Type` lists its public members, and reads, writes and calls them on an object:

```asl
import { Debug } from System.Diagnostics;

class Mob
{
    public hp = 10;
    public name = "orc";
    public level: int { get; set; } = 1;
    public function heal(amount: int): void { self.hp += amount; }
}

const mob = new Mob();
const fields = typeof(Mob).getFields().map(f => f.name + ": " + f.fieldType.name);
Debug.log(fields.join(", "));                         // hp: int, name: string

typeof(Mob).getField("hp")!.setValue(mob, 25);
Debug.log(typeof(Mob).getField("hp")!.getValue(mob)); // 25

typeof(Mob).getMethod("heal")!.invoke(mob, 5);
Debug.log(mob.hp);                                    // 30

typeof(Mob).getProperty("level")!.setValue(mob, 4);
Debug.log(mob.level);                                 // 4
```

| Member | Gives |
|---|---|
| `getFields()`, `getField(name)` | `FieldInfo`: `name`, `fieldType`, `declaringType`, `isStatic`, `getValue`, `setValue` |
| `getProperties()`, `getProperty(name)` | `PropertyInfo`: `name`, `propertyType`, `canRead`, `canWrite`, `getValue`, `setValue` |
| `getMethods()`, `getMethod(name)` | `MethodInfo`: `name`, `returnType`, `parameterNames`, `parameterTypes`, `isStatic`, `invoke` |
| `getBaseType()`, `getInterfaces()` | The type it extends, and the interfaces it implements |
| `isAssignableFrom(other)` | Whether a value of `other` can be held as this type |

`setValue` refuses a value of the wrong type with an exception, and the field is not changed. For a static member,
the object is `null`.

```asl
import { Debug } from System.Diagnostics;

interface IPet { }
class Animal { }
class Dog extends Animal implements IPet { }

Debug.log(typeof(Dog).getBaseType()!.name);              // Animal
Debug.log(typeof(Dog).getInterfaces()[0].name);          // IPet
Debug.log(typeof(Animal).isAssignableFrom(typeof(Dog))); // true
Debug.log(typeof(Dog).isAssignableFrom(typeof(Animal))); // false
```

### Reading attributes

```asl
import { Debug } from System.Diagnostics;
import { Attribute } from System;

class Tag extends Attribute
{
    public name: string;
    public Tag(name: string) { self.name = name; }
}

@Tag("mob")
class Mob
{
    @Tag("health") public hp = 10;
    public function heal(@Tag("amount") amount: int): void { }
}

Debug.log(typeof(Mob).hasAttribute<Tag>());                              // true
Debug.log(typeof(Mob).getField("hp")!.getAttribute<Tag>()!.name);         // health
Debug.log(typeof(Mob).getMethod("heal")!.getParameterAttribute<Tag>(0)!.name);   // amount
Debug.log(typeof(Mob).getAttributes().length);                           // 1
```

`getAttributes()` and `getParameterAttributes(i)` give an `Attribute[]`, in the order written. Each attribute is made
when it is read.

### Finding and making classes

<!-- keywords: getImplementations, createInstance, getClasses -->

```asl
import { Debug } from System.Diagnostics;
import { Types } from System;

interface IPlugin
{
    function start(): string;
}

class Hello implements IPlugin
{
    public function start(): string { return "hello"; }
}

class Bye implements IPlugin
{
    public function start(): string { return "bye"; }
}

const started = typeof(IPlugin).getImplementations().map(type => Types.createInstance<IPlugin>(type).start());
Debug.log(started.join(", "));   // hello, bye
```

- `Types.getClasses()` gives every class of the program that can be made: not abstract, static or generic.
- `getImplementations()` gives the classes that extend or implement a type.
- `Types.createInstance<T>(type, ...arguments)` makes an object with the public constructor that takes as many
  arguments.

`createInstance` throws an exception when no public constructor takes that many arguments, when the class is abstract,
static or generic, and when the object is not a `T`.
