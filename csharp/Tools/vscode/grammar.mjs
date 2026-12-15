// Writes syntaxes/asl.tmLanguage.json: `node grammar.mjs`. The grammar is built here because its regular
// expressions share pieces (a name, a type, the keywords) that JSON cannot name.
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

// ---- Shared pieces --------------------------------------------------------------------------------

const NAME = "[A-Za-z_][A-Za-z0-9_]*";
// Generic arguments, three deep: <int>, <string, List<int>>, <K, Map<string, List<T>>>
const GEN = "<(?:[^<>(){};=]|<(?:[^<>(){};=]|<[^<>(){};=]*>)*>)*>";
// A type named in code: Events.Handler, List<int>, int?, string[], int[][]
const TYPE = `${NAME}(?:\\s*\\.\\s*${NAME})*(?:\\s*${GEN})?\\??(?:\\s*\\[\\s*\\])*`;

const PRIMITIVES = "any|object|void|bool|char|byte|int|long|float|double|string";
const MODIFIERS = "public|private|protected|internal|static|abstract|extern|virtual|override|final|async";
// The lexer's keywords (and the words that are keywords where they stand: function, type, from, get, set)
const KEYWORDS = "module|import|from|class|struct|interface|enum|flags|signal|extends|implements|operator|implicit|explicit"
    + "|public|private|protected|internal|static|abstract|extern|virtual|override|final|const|let|ref|out|function|type"
    + "|if|else|for|foreach|in|while|do|switch|case|default|break|continue|return|yield|async|await|try|catch|finally|throw"
    + "|using|self|super|new|null|true|false|is|typeof|as|when|or|and|not";
const NOT_KEYWORD = `(?!(?:${KEYWORDS}|${PRIMITIVES})\\b)`;

// The library, known on sight: its types and the functions every script reaches without importing them
const LIBRARY_TYPES = [
    "List", "Map", "Set", "Queue", "Stack", "PriorityQueue", "KeyValue", "Iterable", "Iterator", "ReadOnlyList",
    "Func", "Action", "Math", "Random", "JSON", "Object", "Platform", "Debug", "Format",
    "Promise", "PromiseLike", "EventLoop", "Response", "Headers", "RequestInit", "Http", "HttpRequest", "HttpResponse", "Uri",
    "Tag", "Element", "Events", "Screens", "Locale", "StyleSheet", "Stylesheet", "Hooks", "Store", "Ref", "Screen", "ScreenStack", "SafeArea",
    "StringBuilder", "Regex", "Strings", "Numbers", "DateTime", "TimeSpan", "Guid", "Path", "File", "Directory",
    "Exception", "[A-Z][A-Za-z]*Exception",
].join("|");
const LIBRARY_FUNCTIONS = [
    "fetch", "setTimeout", "setInterval", "clearTimeout", "clearInterval", "queueMicrotask",
    "use[A-Z][A-Za-z]*", "phrase",
].join("|");

// ---- Rules ----------------------------------------------------------------------------------------

const repository = {
    // Statements and expressions, with object keys (`name:`) — everywhere but an interpolation hole
    code: {
        patterns: [
            { include: "#property-declaration" },
            { include: "#indexer-declaration" },
            { include: "#field-declaration" },
            { include: "#field-with-value" },
            { include: "#object-key" },
            { include: "#expression" },
        ],
    },

    expression: {
        patterns: [
            { include: "#comments" },
            { include: "#strings" },
            { include: "#import" },
            { include: "#module" },
            { include: "#attribute" },
            { include: "#enum" },
            { include: "#class-declaration" },
            { include: "#type-alias" },
            { include: "#function-declaration" },
            { include: "#method-declaration" },
            { include: "#variable-declaration" },
            { include: "#operator-declaration" },
            { include: "#inheritance" },
            { include: "#new" },
            { include: "#type-test" },
            { include: "#typeof" },
            { include: "#cast" },
            { include: "#arrow-function" },
            { include: "#less-than" },
            { include: "#markup" },
            { include: "#numbers" },
            { include: "#keywords" },
            { include: "#accessor" },
            { include: "#member" },
            { include: "#library-call" },
            { include: "#generic-call" },
            { include: "#call" },
            { include: "#static-type" },
            { include: "#library-type" },
            { include: "#identifier" },
            { include: "#operators" },
            { include: "#punctuation" },
            { include: "#block" },
        ],
    },

    // A brace pair, so a nested `{ }` never closes the one around it
    block: {
        begin: "\\{",
        end: "\\}",
        beginCaptures: { 0: { name: "punctuation.curlybrace.open.asl" } },
        endCaptures: { 0: { name: "punctuation.curlybrace.close.asl" } },
        patterns: [{ include: "#code" }],
    },

    comments: {
        patterns: [
            { name: "comment.line.triple-slash.documentation.asl", begin: "///", end: "$" },
            { name: "comment.line.double-slash.asl", begin: "//", end: "$", beginCaptures: { 0: { name: "punctuation.definition.comment.asl" } } },
            { name: "comment.block.asl", begin: "/\\*", end: "\\*/", captures: { 0: { name: "punctuation.definition.comment.asl" } } },
        ],
    },

    strings: {
        patterns: [
            {
                name: "string.quoted.triple.asl",
                begin: '"""',
                end: '"""',
                captures: { 0: { name: "punctuation.definition.string.asl" } },
            },
            {
                name: "string.quoted.double.verbatim.interpolated.asl",
                begin: '\\$@"|@\\$"',
                end: '"(?!")',
                captures: { 0: { name: "punctuation.definition.string.asl" } },
                patterns: [
                    { name: "constant.character.escape.asl", match: '""' },
                    { name: "constant.character.escape.asl", match: "\\{\\{|\\}\\}" },
                    { include: "#interpolation" },
                ],
            },
            {
                name: "string.quoted.double.verbatim.asl",
                begin: '@"',
                end: '"(?!")',
                captures: { 0: { name: "punctuation.definition.string.asl" } },
                patterns: [{ name: "constant.character.escape.asl", match: '""' }],
            },
            {
                name: "string.quoted.double.interpolated.asl",
                begin: '\\$"',
                end: '"|$',
                captures: { 0: { name: "punctuation.definition.string.asl" } },
                patterns: [
                    { name: "constant.character.escape.asl", match: "\\\\." },
                    { name: "constant.character.escape.asl", match: "\\{\\{|\\}\\}" },
                    { include: "#interpolation" },
                ],
            },
            {
                name: "string.quoted.double.asl",
                begin: '"',
                end: '"|$',
                captures: { 0: { name: "punctuation.definition.string.asl" } },
                patterns: [{ name: "constant.character.escape.asl", match: "\\\\." }],
            },
            {
                name: "string.quoted.single.asl",
                match: "'(?:(\\\\.)|[^'\\\\])'",
                captures: { 1: { name: "constant.character.escape.asl" } },
            },
        ],
    },

    // $"{gold,8:N0}": the hole is code, its width and format are not
    interpolation: {
        name: "meta.interpolation.asl",
        begin: "\\{",
        end: "(,\\s*-?\\d+)?(?:(:)([^}\"]*))?(\\})",
        beginCaptures: { 0: { name: "punctuation.definition.interpolation.begin.asl" } },
        endCaptures: {
            1: { name: "constant.other.format-spec.asl" },
            2: { name: "punctuation.separator.colon.asl" },
            3: { name: "constant.other.format-spec.asl" },
            4: { name: "punctuation.definition.interpolation.end.asl" },
        },
        patterns: [{ include: "#expression" }],
    },

    numbers: {
        patterns: [
            { name: "constant.numeric.hex.asl", match: "\\b0[xX][0-9A-Fa-f_]+[uUlL]*\\b" },
            { name: "constant.numeric.binary.asl", match: "\\b0[bB][01_]+[uUlL]*\\b" },
            { name: "constant.numeric.decimal.asl", match: "(?:\\b[0-9][0-9_]*(?:\\.[0-9][0-9_]*)?|\\.[0-9][0-9_]*)(?:[eE][+-]?[0-9]+)?[fFdDmMuUlL]*\\b" },
        ],
    },

    // import { List, useState } from React.Hooks;
    import: {
        begin: "\\b(import|using)\\b",
        end: ";|(?=\\})",
        beginCaptures: { 1: { name: "keyword.control.import.asl" } },
        endCaptures: { 0: { name: "punctuation.terminator.statement.asl" } },
        patterns: [
            { include: "#comments" },
            {
                match: `\\b(from)\\s+(${NAME}(?:\\s*\\.\\s*${NAME})*)`,
                captures: { 1: { name: "keyword.control.from.asl" }, 2: { patterns: [{ include: "#namespace-name" }] } },
            },
            {
                begin: "\\{",
                end: "\\}",
                captures: { 0: { name: "punctuation.curlybrace.asl" } },
                patterns: [
                    { include: "#comments" },
                    { name: "entity.name.type.asl", match: "\\b[A-Z][A-Za-z0-9_]*\\b" },
                    { name: "entity.name.function.asl", match: `\\b${NAME}\\b` },
                    { name: "punctuation.separator.comma.asl", match: "," },
                ],
            },
            { include: "#namespace-name" },
        ],
    },

    "namespace-name": {
        patterns: [
            { name: "entity.name.namespace.asl", match: `\\b${NAME}\\b` },
            { name: "punctuation.accessor.asl", match: "\\." },
        ],
    },

    module: {
        match: `\\b(module)\\s+(${NAME}(?:\\s*\\.\\s*${NAME})*)`,
        captures: { 1: { name: "storage.type.namespace.asl" }, 2: { patterns: [{ include: "#namespace-name" }] } },
    },

    // [Inline], @Expose
    attribute: {
        match: `(?:(@)\\s*(${NAME}(?:\\.${NAME})*))|(?:^\\s*(\\[)\\s*([A-Z][A-Za-z0-9_]*)(?=\\s*[\\](]))`,
        captures: {
            1: { name: "punctuation.definition.annotation.asl" },
            2: { name: "entity.name.type.attribute.asl" },
            3: { name: "punctuation.definition.annotation.asl" },
            4: { name: "entity.name.type.attribute.asl" },
        },
    },

    // enum Mood { Calm, Angry = 4 }, flags Layers { ... }
    enum: {
        begin: `\\b(enum|flags)\\s+(?:(enum)\\s+)?(${NAME})`,
        end: "(?<=\\})|(?=;)",
        beginCaptures: {
            1: { name: "storage.type.enum.asl" },
            2: { name: "storage.type.enum.asl" },
            3: { name: "entity.name.type.enum.asl" },
        },
        patterns: [
            { include: "#comments" },
            { include: "#inheritance" },
            {
                begin: "\\{",
                end: "\\}",
                captures: { 0: { name: "punctuation.curlybrace.asl" } },
                patterns: [
                    { include: "#comments" },
                    { include: "#attribute" },
                    { name: "variable.other.enummember.asl", match: `\\b${NAME}\\b` },
                    { include: "#numbers" },
                    { include: "#strings" },
                    { include: "#operators" },
                    { include: "#punctuation" },
                ],
            },
        ],
    },

    // class Dog<T extends Animal> extends Animal implements IPet, struct Vec, interface IPet
    "class-declaration": {
        match: `\\b(class|struct|interface)\\s+(${NAME})\\s*(${GEN})?`,
        captures: {
            1: { name: "storage.type.$1.asl" },
            2: { name: "entity.name.type.$1.asl" },
            3: { patterns: [{ include: "#type-parameters-inner" }] },
        },
    },

    // type Card = { title: string, rare?: bool };  type Size = "small" | "large" | int;  type Op = (a: int) => int;
    "type-alias": {
        begin: `\\b(type)\\s+(${NAME})\\s*(${GEN})?\\s*(=)(?!=)`,
        end: ";|(?=\\})",
        beginCaptures: {
            1: { name: "storage.type.type.asl" },
            2: { name: "entity.name.type.alias.asl" },
            3: { patterns: [{ include: "#type-parameters-inner" }] },
            4: { name: "keyword.operator.assignment.asl" },
        },
        endCaptures: { 0: { name: "punctuation.terminator.statement.asl" } },
        patterns: [{ include: "#type-expression" }],
    },

    // function name<T>(a: int, b = 1, ...rest: int[], { width = 3 }: Props): Type — in a module, a class, a script
    "function-declaration": {
        begin: `\\b(?:(async)\\s+)?(function)\\s+(${NAME})\\s*(${GEN})?`,
        end: "(?=[{;])|(?<=;)",
        beginCaptures: {
            1: { name: "storage.modifier.async.asl" },
            2: { name: "storage.type.function.asl" },
            3: { name: "entity.name.function.asl" },
            4: { patterns: [{ include: "#type-parameters-inner" }] },
        },
        patterns: [{ include: "#signature" }],
    },

    // A constructor (named as its class) or a method written without `function`, after its modifiers:
    // public Dog(name: string), public static pick<T>(a: T): T
    "method-declaration": {
        begin: `\\b((?:(?:${MODIFIERS})\\s+)+)(?!(?:function|class|struct|interface|enum|flags|type|const|let|module|operator|implicit|explicit|signal)\\b)(${NAME})\\s*(${GEN})?(?=\\s*\\()`,
        end: "(?=[{;])|(?<=;)",
        beginCaptures: {
            1: { patterns: [{ include: "#keywords" }] },
            2: { name: "entity.name.function.asl" },
            3: { patterns: [{ include: "#type-parameters-inner" }] },
        },
        patterns: [{ include: "#signature" }],
    },

    // The parameters, then the return type
    signature: {
        patterns: [
            { include: "#comments" },
            { include: "#parameters" },
            { include: "#return-type" },
        ],
    },

    parameters: {
        begin: "\\(",
        end: "\\)",
        beginCaptures: { 0: { name: "punctuation.definition.parameters.begin.asl" } },
        endCaptures: { 0: { name: "punctuation.definition.parameters.end.asl" } },
        patterns: [{ include: "#parameter" }],
    },

    // One parameter: a name (or a destructured group), its type, its default
    parameter: {
        patterns: [
            { include: "#comments" },
            { name: "keyword.operator.spread.asl", match: "\\.\\.\\." },
            { name: "storage.modifier.$0.asl", match: "\\b(?:ref|out|in)\\b" },
            {
                // { label, width = 3 }: Props
                begin: "\\{",
                end: "\\}",
                beginCaptures: { 0: { name: "punctuation.definition.binding-pattern.begin.asl" } },
                endCaptures: { 0: { name: "punctuation.definition.binding-pattern.end.asl" } },
                patterns: [
                    { include: "#comments" },
                    { include: "#default-value" },
                    { name: "variable.parameter.asl", match: `\\b${NAME}\\b` },
                    { name: "punctuation.separator.comma.asl", match: "," },
                ],
            },
            {
                match: `\\b(${NAME})\\s*(\\?)?(?=\\s*[:,)=])`,
                captures: { 1: { name: "variable.parameter.asl" }, 2: { name: "keyword.operator.optional.asl" } },
            },
            { include: "#type-annotation" },
            { include: "#default-value" },
            { name: "punctuation.separator.comma.asl", match: "," },
        ],
    },

    "default-value": {
        begin: "=(?!=|>)",
        end: "(?=[,)}])",
        beginCaptures: { 0: { name: "keyword.operator.assignment.asl" } },
        patterns: [{ include: "#expression" }],
    },

    // : Type, after a parameter, a field, a let or a const
    "type-annotation": {
        begin: ":(?!:)",
        end: "(?=[,)=;}]|\\bin\\b)|$",
        beginCaptures: { 0: { name: "punctuation.separator.type.asl" } },
        patterns: [{ include: "#type-expression" }],
    },

    // ): Type { — the body (or the `;` of a declaration without one) ends it
    "return-type": {
        begin: ":(?!:)",
        end: "(?=[{;])",
        beginCaptures: { 0: { name: "punctuation.separator.type.asl" } },
        patterns: [{ include: "#type-expression" }],
    },

    // A type where a type is written: unions of types and literals, shapes, function types, generics
    "type-expression": {
        patterns: [
            { include: "#comments" },
            { include: "#strings" },
            { include: "#numbers" },
            { name: "keyword.type.$0.asl", match: `\\b(?:${PRIMITIVES})\\b` },
            { name: "constant.language.null.asl", match: "\\bnull\\b" },
            { name: "storage.modifier.$0.asl", match: "\\b(?:extends|implements)\\b" },
            { name: "keyword.operator.type.union.asl", match: "\\|" },
            { name: "storage.type.function.arrow.asl", match: "=>" },
            {
                // A shape: { title: string, rare?: bool }
                begin: "\\{",
                end: "\\}",
                beginCaptures: { 0: { name: "punctuation.definition.block.asl" } },
                endCaptures: { 0: { name: "punctuation.definition.block.asl" } },
                patterns: [
                    { include: "#comments" },
                    {
                        match: `\\b(${NAME})\\s*(\\?)?\\s*(?=:)`,
                        captures: { 1: { name: "variable.other.property.asl" }, 2: { name: "keyword.operator.optional.asl" } },
                    },
                    {
                        match: `\\b(${NAME})\\s*(\\?)?\\s*(?=[,}])`,
                        captures: { 1: { name: "variable.other.property.asl" }, 2: { name: "keyword.operator.optional.asl" } },
                    },
                    {
                        // A field given a default where the shape is a parameter's: { width = 1 }
                        match: `\\b(${NAME})\\s*(?==(?!=))`,
                        captures: { 1: { name: "variable.other.property.asl" } },
                    },
                    { begin: ":(?!:)", end: "(?=[,}])", beginCaptures: { 0: { name: "punctuation.separator.type.asl" } }, patterns: [{ include: "#type-expression" }] },
                    { include: "#default-value" },
                    { name: "punctuation.separator.comma.asl", match: "," },
                ],
            },
            {
                // A function type's parameters: (value: int) => void
                begin: "\\(",
                end: "\\)",
                beginCaptures: { 0: { name: "punctuation.definition.parameters.begin.asl" } },
                endCaptures: { 0: { name: "punctuation.definition.parameters.end.asl" } },
                patterns: [{ include: "#parameter" }],
            },
            {
                begin: "<",
                end: ">",
                beginCaptures: { 0: { name: "punctuation.definition.typeparameters.begin.asl" } },
                endCaptures: { 0: { name: "punctuation.definition.typeparameters.end.asl" } },
                patterns: [{ include: "#type-expression" }, { name: "punctuation.separator.comma.asl", match: "," }],
            },
            { include: "#library-type" },
            { name: "entity.name.type.asl", match: `\\b${NAME}\\b` },
            { name: "punctuation.accessor.asl", match: "\\." },
            { name: "punctuation.squarebracket.asl", match: "[\\[\\]]" },
            { name: "keyword.operator.nullable.asl", match: "\\?" },
        ],
    },

    // <T>, <T extends Base implements IFoo, K>
    "type-parameters-inner": {
        patterns: [
            { name: "storage.modifier.$0.asl", match: "\\b(?:extends|implements)\\b" },
            { include: "#type-inner" },
        ],
    },

    // let score = 0;  const name: string = "x";  const [a, b] = pair;  foreach (const item in items)
    "variable-declaration": {
        patterns: [
            {
                match: "\\b(let|const)\\s*(\\[)([^\\]]*)(\\])",
                captures: {
                    1: { name: "storage.type.$1.asl" },
                    2: { name: "punctuation.definition.binding-pattern.array.asl" },
                    3: { patterns: [{ name: "variable.other.readwrite.asl", match: `\\b${NAME}\\b` }, { include: "#punctuation" }] },
                    4: { name: "punctuation.definition.binding-pattern.array.asl" },
                },
            },
            {
                begin: `\\b(let|const)\\s+(${NAME})\\s*(\\??)`,
                end: "(?=[=;,)]|\\bin\\b)|$",
                beginCaptures: {
                    1: { name: "storage.type.$1.asl" },
                    2: { name: "variable.other.declaration.asl" },
                    3: { name: "keyword.operator.optional.asl" },
                },
                patterns: [{ include: "#type-annotation" }],
            },
        ],
    },

    // A field, a line of its own: public name: string = "";  hp?: int;
    "field-declaration": {
        patterns: [
            {
                // After its modifiers it can be nothing else
                begin: `^\\s*((?:(?:${MODIFIERS}|const)\\s+)+)(${NOT_KEYWORD}${NAME})\\s*(\\??)\\s*(?=:(?!:))`,
                end: "(?=[=;])|$",
                beginCaptures: {
                    1: { patterns: [{ include: "#keywords" }] },
                    2: { name: "variable.other.property.declaration.asl" },
                    3: { name: "keyword.operator.optional.asl" },
                },
                patterns: [{ include: "#type-annotation" }],
            },
            {
                // With none, only `name: Type;` or `name: Type = ...`: the last line of an object written over
                // several (`fill: max > 0 ? a : b };`) is not one
                begin: `^\\s*(${NOT_KEYWORD}${NAME})\\s*(\\??)\\s*(?=:(?!:)[\\w<>,.\\[\\]?|" ]+(?:=(?!=)|;\\s*(?://.*)?$))`,
                end: "(?=[=;])",
                beginCaptures: {
                    1: { name: "variable.other.property.declaration.asl" },
                    2: { name: "keyword.operator.optional.asl" },
                },
                patterns: [{ include: "#type-annotation" }],
            },
        ],
    },

    // A field with no type, after its modifiers: public static count = 0;
    "field-with-value": {
        match: `^\\s*((?:(?:${MODIFIERS})\\s+)+)(${NOT_KEYWORD}${NAME})\\s*(?==(?!=))`,
        captures: {
            1: { patterns: [{ include: "#keywords" }] },
            2: { name: "variable.other.property.declaration.asl" },
        },
    },

    // A property's type ends at its accessor block.
    "property-declaration": {
        // From the line's start when it begins one, so a field's rule (which starts there) does not take it first
        match: `(?:^\\s*)?\\b((?:(?:${MODIFIERS})\\s+)*)(${NAME})(\\s*:)\\s*(${TYPE})(?=\\s*\\{\\s*(?:(?:public|private|protected|internal)\\s+)?(?:get|set)\\b)`,
        captures: {
            1: { patterns: [{ include: "#keywords" }] },
            2: { name: "variable.other.property.declaration.asl" },
            3: { name: "punctuation.separator.type.asl" },
            4: { patterns: [{ include: "#type-inner" }] },
        },
    },

    "indexer-declaration": {
        // Only where a declaration starts, a typed parameter in its brackets: `self[0] = 1` is an index
        begin: `^\\s*((?:(?:${MODIFIERS})\\s+)*)(self)(?=\\s*\\[\\s*${NAME}\\s*\\??\\s*:)`,
        end: "(?=[{;])",
        beginCaptures: { 1: { patterns: [{ include: "#keywords" }] }, 2: { name: "variable.language.self.asl" } },
        patterns: [
            {
                // self[path: string, at = 0]: its parameters end at the bracket (`int[]` a type in them)
                begin: "\\[",
                end: "\\]",
                beginCaptures: { 0: { name: "punctuation.squarebracket.asl" } },
                endCaptures: { 0: { name: "punctuation.squarebracket.asl" } },
                patterns: [
                    { include: "#comments" },
                    {
                        match: `\\b(${NAME})\\s*(\\?)?(?=\\s*[:,\\]=])`,
                        captures: { 1: { name: "variable.parameter.asl" }, 2: { name: "keyword.operator.optional.asl" } },
                    },
                    {
                        begin: ":(?!:)",
                        end: "(?=[,=\\]])",
                        beginCaptures: { 0: { name: "punctuation.separator.type.asl" } },
                        patterns: [{ name: "punctuation.squarebracket.asl", match: "\\[\\s*\\]" }, { include: "#type-expression" }],
                    },
                    {
                        begin: "=(?!=|>)",
                        end: "(?=[,\\]])",
                        beginCaptures: { 0: { name: "keyword.operator.assignment.asl" } },
                        patterns: [{ include: "#expression" }],
                    },
                    { name: "punctuation.separator.comma.asl", match: "," },
                ],
            },
            { include: "#return-type" },
        ],
    },

    // operator +(...): Vec, implicit operator(...): Vec
    "operator-declaration": {
        begin: `\\b(operator)\\s*(\\[\\s*\\]=?|>>>=|<<=|>>=|>>>|<<|>>|==|!=|<=|>=|\\+\\+|--|[-+*/%&|^]=?|[!~<>]|true\\b|false\\b)?(?=\\s*\\()`,
        end: "(?=[{;])",
        beginCaptures: {
            1: { name: "storage.type.operator.asl" },
            2: { name: "entity.name.function.operator.asl" },
        },
        patterns: [{ include: "#signature" }],
    },

    // extends Animal implements IPet, IFoo
    inheritance: {
        match: `\\b(extends|implements)\\s+(${TYPE}(?:\\s*,\\s*${NOT_KEYWORD}${TYPE})*)`,
        captures: {
            1: { name: "storage.modifier.$1.asl" },
            2: { patterns: [{ include: "#type-inner" }] },
        },
    },

    // new Dog("rex"), new List<int> { 1, 2 }, new int[8]
    new: {
        match: `\\b(new)\\b(?:\\s+(${NAME}(?:\\s*\\.\\s*${NAME})*(?:\\s*${GEN})?))?`,
        captures: {
            1: { name: "keyword.operator.new.asl" },
            2: { patterns: [{ include: "#type-inner" }] },
        },
    },

    // x is Dog d, x as Dog
    "type-test": {
        match: `\\b(is|as)\\s+(?:(not)\\s+)?(${NOT_KEYWORD}${TYPE})`,
        captures: {
            1: { name: "keyword.operator.$1.asl" },
            2: { name: "keyword.operator.not.asl" },
            3: { patterns: [{ include: "#type-inner" }] },
        },
    },

    typeof: {
        match: `\\b(typeof)\\s*(\\()\\s*(${TYPE})\\s*(\\))`,
        captures: {
            1: { name: "keyword.operator.typeof.asl" },
            2: { name: "punctuation.parenthesis.open.asl" },
            3: { patterns: [{ include: "#type-inner" }] },
            4: { name: "punctuation.parenthesis.close.asl" },
        },
    },

    // (int)x, (Dog)(any)thing
    cast: {
        match: `(?<![\\w)\\]])(\\()\\s*((?:${PRIMITIVES})\\b(?:\\s*\\?)?(?:\\s*\\[\\s*\\])*|[A-Z][A-Za-z0-9_]*(?:\\s*\\.\\s*${NAME})*(?:\\s*${GEN})?(?:\\s*\\[\\s*\\])*)\\s*(\\))(?=[\\w("'$@])`,
        captures: {
            1: { name: "punctuation.parenthesis.open.asl" },
            2: { patterns: [{ include: "#type-inner" }] },
            3: { name: "punctuation.parenthesis.close.asl" },
        },
    },

    // s => s.shown, (a, b) => ..., (x: int) => ..., async () => ...
    "arrow-function": {
        patterns: [
            {
                match: `(?<!\\bwhen\\s)\\b(?!_\\b)(${NOT_KEYWORD}${NAME})\\s*(?==>)`,
                captures: { 1: { name: "variable.parameter.asl" } },
            },
            {
                begin: "\\((?=[^()]*(?:\\([^()]*\\)[^()]*)*\\)\\s*(?::[^=;{]*)?=>)",
                end: "\\)",
                beginCaptures: { 0: { name: "punctuation.definition.parameters.begin.asl" } },
                endCaptures: { 0: { name: "punctuation.definition.parameters.end.asl" } },
                patterns: [{ include: "#parameter" }],
            },
        ],
    },

    // A less-than after a value compares (or opens type arguments): it never opens markup. This is the
    // lexer's own rule — an element starts only where a value is expected.
    "less-than": {
        match: "(?<=[\\w)\\]\"'])(?<!\\breturn)(?<!\\byield)(?<!\\bawait)(?<!\\bcase)(?<!\\belse)(?<!\\bin)(?<!\\bdo)(?<!\\bthrow)(?<!\\bdefault)(?<!\\bwhen)(?<!\\bor)\\s*(<<=|<<|<=|<)",
        captures: { 1: { name: "keyword.operator.comparison.asl" } },
    },

    keywords: {
        patterns: [
            { name: "keyword.control.flow.async.asl", match: "\\b(?:await|yield)\\b" },
            { name: "keyword.control.flow.asl", match: "\\b(?:return|throw|break|continue)\\b" },
            { name: "keyword.control.conditional.asl", match: "\\b(?:if|else|switch|case|default)\\b" },
            { name: "keyword.control.loop.asl", match: "\\b(?:for|foreach|in|while|do)\\b" },
            { name: "keyword.control.exception.asl", match: "\\b(?:try|catch|finally)\\b" },
            { name: "keyword.control.pattern.asl", match: "\\b(?:when|or|and|not)\\b(?!\\s*[=:(.])" },
            { name: "storage.modifier.async.asl", match: "\\basync\\b" },
            { name: "storage.modifier.asl", match: `\\b(?:${MODIFIERS}|ref|out|extends|implements|implicit|explicit)\\b` },
            { name: "storage.type.$0.asl", match: "\\b(?:let|const)\\b" },
            { name: "storage.type.asl", match: "\\b(?:class|struct|interface|enum|flags|signal|operator|module|function)\\b" },
            { name: "keyword.control.import.asl", match: "\\b(?:import|using)\\b" },
            { name: "keyword.operator.$0.asl", match: "\\b(?:new|is|as|typeof)\\b" },
            { name: "variable.language.$0.asl", match: "\\b(?:self|super)\\b" },
            { name: "constant.language.$0.asl", match: "\\b(?:true|false|null)\\b" },
            { name: "variable.language.discard.asl", match: "\\b_\\b" },
            { name: "keyword.type.$0.asl", match: `\\b(?:${PRIMITIVES})\\b` },
        ],
    },

    // { get; set; }, public get { ... }
    accessor: {
        match: "\\b(get|set)\\b(?=\\s*[;{])",
        captures: { 1: { name: "storage.type.accessor.$1.asl" } },
    },

    // .name(...) is a method, .name a field or property
    member: {
        patterns: [
            {
                match: `(\\?\\.|\\.)\\s*(${NAME})\\s*(${GEN})?(?=\\s*\\()`,
                captures: {
                    1: { name: "punctuation.accessor.asl" },
                    2: { name: "entity.name.function.member.asl" },
                    3: { patterns: [{ include: "#type-inner" }] },
                },
            },
            {
                match: `(\\?\\.|\\.)\\s*(${NAME})`,
                captures: {
                    1: { name: "punctuation.accessor.asl" },
                    2: { name: "variable.other.property.asl" },
                },
            },
        ],
    },

    // fetch(...), setTimeout(...), useState(...): the library's own, everywhere
    "library-call": {
        match: `\\b(${LIBRARY_FUNCTIONS})\\s*(${GEN})?(?=\\s*\\()`,
        captures: {
            1: { name: "support.function.asl" },
            2: { patterns: [{ include: "#type-inner" }] },
        },
    },

    // useState<int>(0), get<Dog>()
    "generic-call": {
        match: `\\b(${NOT_KEYWORD}${NAME})\\s*(${GEN})(?=\\s*\\()`,
        captures: {
            1: { name: "entity.name.function.asl" },
            2: { patterns: [{ include: "#type-inner" }] },
        },
    },

    call: {
        match: `\\b(${NOT_KEYWORD}${NAME})(?=\\s*\\()`,
        captures: { 1: { name: "entity.name.function.asl" } },
    },

    // Math.PI(), Mood.Calm, StyleSheet.create: a capitalised name before a dot is a type (or a module)
    "static-type": {
        match: `\\b(${NOT_KEYWORD}[A-Z][A-Za-z0-9_]*)(?=\\s*\\??\\.\\s*[A-Za-z_])`,
        captures: { 1: { patterns: [{ include: "#library-type" }, { name: "entity.name.type.asl", match: ".+" }] } },
    },

    "library-type": {
        name: "support.class.asl",
        match: `\\b(?:${LIBRARY_TYPES})\\b`,
    },

    identifier: {
        patterns: [
            { name: "variable.other.constant.asl", match: "\\b[A-Z][A-Z0-9_]+\\b(?![a-z])" },
            { name: "variable.other.readwrite.asl", match: `\\b${NAME}\\b` },
        ],
    },

    // An object key or a named argument: { name: "rex" }, f(1, { width: 4 })
    "object-key": {
        match: `(?:^|(?<=[{,(\\[]))\\s*(?:\\b(${NOT_KEYWORD}${NAME})|("[^"]*"))\\s*(:)(?!:)`,
        captures: {
            1: { name: "variable.other.property.key.asl" },
            2: { name: "variable.other.property.key.asl" },
            3: { name: "punctuation.separator.key-value.asl" },
        },
    },

    operators: {
        patterns: [
            { name: "storage.type.function.arrow.asl", match: "=>" },
            { name: "keyword.operator.spread.asl", match: "\\.\\.\\." },
            { name: "keyword.operator.null-coalescing.asl", match: "\\?\\?=?" },
            { name: "keyword.operator.optional-chain.asl", match: "\\?\\." },
            { name: "keyword.operator.assignment.compound.asl", match: ">>>=|<<=|>>=|[-+*/%&|^]=" },
            { name: "keyword.operator.comparison.asl", match: "==|!=|<=|>=" },
            { name: "keyword.operator.logical.asl", match: "&&|\\|\\||!" },
            { name: "keyword.operator.increment.asl", match: "\\+\\+|--" },
            { name: "keyword.operator.bitwise.asl", match: ">>>|<<|>>|[&|^~]" },
            { name: "keyword.operator.assignment.asl", match: "=" },
            { name: "keyword.operator.arithmetic.asl", match: "[-+*/%]" },
            { name: "keyword.operator.comparison.asl", match: "[<>]" },
            { name: "keyword.operator.conditional.asl", match: "[?:]" },
        ],
    },

    punctuation: {
        patterns: [
            { name: "punctuation.terminator.statement.asl", match: ";" },
            { name: "punctuation.separator.comma.asl", match: "," },
            { name: "punctuation.accessor.asl", match: "\\." },
            { name: "punctuation.parenthesis.asl", match: "[()]" },
            { name: "punctuation.squarebracket.asl", match: "[\\[\\]]" },
        ],
    },

    // Inside a type named in code: List<Map<string, Dog>>
    "type-inner": {
        patterns: [
            { name: "keyword.type.$0.asl", match: `\\b(?:${PRIMITIVES})\\b` },
            { include: "#library-type" },
            { name: "entity.name.type.asl", match: `\\b${NAME}\\b` },
            { name: "punctuation.definition.typeparameters.asl", match: "[<>]" },
            { name: "punctuation.accessor.asl", match: "\\.(?!\\.)" },
            { name: "punctuation.separator.comma.asl", match: "," },
            { name: "punctuation.squarebracket.asl", match: "[\\[\\]]" },
            { name: "keyword.operator.nullable.asl", match: "\\?" },
        ],
    },

    // ---- Markup: <View style={...}>text {value}</View>, <Icon />, <>...</> --------------------------

    markup: {
        patterns: [
            { include: "#markup-fragment" },
            { include: "#markup-element" },
        ],
    },

    "markup-element": {
        name: "meta.tag.asl",
        begin: "(<)([A-Za-z_][A-Za-z0-9_.]*)",
        end: "(/>)|(</)(\\2)\\s*(>)",
        beginCaptures: {
            1: { name: "punctuation.definition.tag.begin.asl" },
            2: { patterns: [{ include: "#markup-name" }] },
        },
        endCaptures: {
            1: { name: "punctuation.definition.tag.end.asl" },
            2: { name: "punctuation.definition.tag.begin.asl" },
            3: { patterns: [{ include: "#markup-name" }] },
            4: { name: "punctuation.definition.tag.end.asl" },
        },
        patterns: [
            { include: "#markup-attributes" },
            { include: "#markup-children" },
        ],
    },

    "markup-fragment": {
        name: "meta.tag.fragment.asl",
        begin: "(<)(>)",
        end: "(</)(>)",
        beginCaptures: { 1: { name: "punctuation.definition.tag.begin.asl" }, 2: { name: "punctuation.definition.tag.end.asl" } },
        endCaptures: { 1: { name: "punctuation.definition.tag.begin.asl" }, 2: { name: "punctuation.definition.tag.end.asl" } },
        patterns: [{ include: "#markup-children" }],
    },

    // The tag's header, from its name to `>` (or up to `/>`, which ends the element itself)
    "markup-attributes": {
        name: "meta.tag.attributes.asl",
        begin: "\\G",
        end: "(?=/>)|(>)",
        endCaptures: { 1: { name: "punctuation.definition.tag.end.asl" } },
        patterns: [
            { include: "#comments" },
            {
                match: "\\b([A-Za-z_][A-Za-z0-9_.-]*)\\s*(=)?",
                captures: {
                    1: { name: "entity.other.attribute-name.asl" },
                    2: { name: "keyword.operator.assignment.asl" },
                },
            },
            { include: "#strings" },
            { include: "#numbers" },
            { include: "#markup-expression" },
        ],
    },

    // Between the tags: text (no code colours), elements, and {values}
    "markup-children": {
        patterns: [
            { include: "#markup-fragment" },
            { include: "#markup-element" },
            { include: "#markup-expression" },
            { name: "meta.tag.text.asl string.unquoted.text.asl", match: "[^<{]+" },
        ],
    },

    "markup-expression": {
        name: "meta.embedded.expression.asl",
        begin: "\\{",
        end: "\\}",
        beginCaptures: { 0: { name: "punctuation.section.embedded.begin.asl" } },
        endCaptures: { 0: { name: "punctuation.section.embedded.end.asl" } },
        patterns: [{ include: "#code" }],
    },

    "markup-name": {
        patterns: [
            { name: "support.class.component.asl", match: "[A-Z][A-Za-z0-9_]*" },
            { name: "entity.name.tag.asl", match: "[a-z_][A-Za-z0-9_]*" },
            { name: "punctuation.accessor.asl", match: "\\." },
        ],
    },
};

const grammar = {
    $schema: "https://raw.githubusercontent.com/martinring/tmlanguage/master/tmlanguage.json",
    name: "ASL",
    scopeName: "source.asl",
    patterns: [{ include: "#code" }],
    repository,
};

const here = dirname(fileURLToPath(import.meta.url));
writeFileSync(join(here, "syntaxes", "asl.tmLanguage.json"), JSON.stringify(grammar, null, 2) + "\n");
console.log("syntaxes/asl.tmLanguage.json written");
