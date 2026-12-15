#nullable enable
namespace ASL.Forge;

/// <summary>TOML's and XML's externs: documents read into <c>TomlTable</c>s and <c>XmlElement</c>s, worked on in place
/// and written back, all of it native.</summary>
internal static unsafe partial class ForgeLibrary
{
    private static delegate*<ForgeInstruction*, ulong*, ForgeInstruction*> DataNamed(string name) => name switch
    {
        "System.TOML.parse" => &ForgeTOML.Parse,
        "System.TOML.stringify" => &ForgeTOML.Stringify,
        "System.TomlTable.get" => &ForgeTOML.Get,
        "System.TomlTable.getString" => &ForgeTOML.GetString,
        "System.TomlTable.getInt" => &ForgeTOML.GetInt,
        "System.TomlTable.getLong" => &ForgeTOML.GetLong,
        "System.TomlTable.getDouble" => &ForgeTOML.GetDouble,
        "System.TomlTable.getBool" => &ForgeTOML.GetBool,
        "System.TomlTable.getTable" => &ForgeTOML.GetTable,
        "System.TomlTable.getArray" => &ForgeTOML.GetArray,
        "System.TomlTable.has" => &ForgeTOML.Has,
        "System.TomlTable.set" => &ForgeTOML.Set,
        "System.TomlTable.remove" => &ForgeTOML.Remove,
        "System.TomlTable.keys" => &ForgeTOML.Keys,
        "System.TomlArray.get" => &ForgeTOML.ItemAt,
        "System.TomlArray.getString" => &ForgeTOML.StringAt,
        "System.TomlArray.getInt" => &ForgeTOML.IntAt,
        "System.TomlArray.getLong" => &ForgeTOML.LongAt,
        "System.TomlArray.getDouble" => &ForgeTOML.DoubleAt,
        "System.TomlArray.getBool" => &ForgeTOML.BoolAt,
        "System.TomlArray.getTable" => &ForgeTOML.TableAt,
        "System.TomlArray.getArray" => &ForgeTOML.ArrayAt,
        "System.TomlArray.set" => &ForgeTOML.SetAt,
        "System.TomlArray.add" => &ForgeTOML.Add,
        "System.TomlArray.removeAt" => &ForgeTOML.RemoveAt,
        "System.TomlArray.values" => &ForgeTOML.Values,
        "System.TomlArray.inline" => &ForgeTOML.Inline,
        "System.XML.parse" => &ForgeXML.Parse,
        "System.XML.stringify" => &ForgeXML.Stringify,
        "System.XML.escape" => &ForgeXML.Escape,
        "System.XmlElement.childAt" => &ForgeXML.ChildAt,
        "System.XmlElement.attribute" => &ForgeXML.Attribute,
        "System.XmlElement.setAttribute" => &ForgeXML.SetAttribute,
        "System.XmlElement.set" => &ForgeXML.Set,
        "System.XmlElement.removeAttribute" => &ForgeXML.RemoveAttribute,
        "System.XmlElement.attributes" => &ForgeXML.AttributeNames,
        "System.XmlElement.children" => &ForgeXML.Children,
        "System.XmlElement.find" => &ForgeXML.Find,
        "System.XmlElement.findAll" => &ForgeXML.FindAll,
        "System.XmlElement.add" => &ForgeXML.Add,
        "System.XmlElement.remove" => &ForgeXML.Remove,
        "System.XmlElement.innerText" => &ForgeXML.InnerText,
        _ => null,
    };
}
