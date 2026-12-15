use crate::forge::forge_library::{ForgeHandler, ForgeLibrary};
use crate::forge::forge_toml::ForgeTOML;
use crate::forge::forge_xml::ForgeXML;

/// TOML's and XML's externs: documents read into `TomlTable`s and `XmlElement`s, worked on in place and written back,
/// all of it native.
impl ForgeLibrary {
    pub(crate) fn data_named(name: &str) -> Option<ForgeHandler> {
        let handler: ForgeHandler = match name {
            "System.TOML.parse" => ForgeTOML::parse,
            "System.TOML.stringify" => ForgeTOML::stringify,
            "System.TomlTable.get" => ForgeTOML::get,
            "System.TomlTable.getString" => ForgeTOML::get_string,
            "System.TomlTable.getInt" => ForgeTOML::get_int,
            "System.TomlTable.getLong" => ForgeTOML::get_long,
            "System.TomlTable.getDouble" => ForgeTOML::get_double,
            "System.TomlTable.getBool" => ForgeTOML::get_bool,
            "System.TomlTable.getTable" => ForgeTOML::get_table,
            "System.TomlTable.getArray" => ForgeTOML::get_array,
            "System.TomlTable.has" => ForgeTOML::has,
            "System.TomlTable.set" => ForgeTOML::set,
            "System.TomlTable.remove" => ForgeTOML::remove,
            "System.TomlTable.keys" => ForgeTOML::keys,
            "System.TomlArray.get" => ForgeTOML::item_at,
            "System.TomlArray.getString" => ForgeTOML::string_at,
            "System.TomlArray.getInt" => ForgeTOML::int_at,
            "System.TomlArray.getLong" => ForgeTOML::long_at,
            "System.TomlArray.getDouble" => ForgeTOML::double_at,
            "System.TomlArray.getBool" => ForgeTOML::bool_at,
            "System.TomlArray.getTable" => ForgeTOML::table_at,
            "System.TomlArray.getArray" => ForgeTOML::array_at,
            "System.TomlArray.set" => ForgeTOML::set_at,
            "System.TomlArray.add" => ForgeTOML::add,
            "System.TomlArray.removeAt" => ForgeTOML::remove_at,
            "System.TomlArray.values" => ForgeTOML::values,
            "System.TomlArray.inline" => ForgeTOML::inline,
            "System.XML.parse" => ForgeXML::parse,
            "System.XML.stringify" => ForgeXML::stringify,
            "System.XML.escape" => ForgeXML::escape,
            "System.XmlElement.childAt" => ForgeXML::child_at,
            "System.XmlElement.attribute" => ForgeXML::attribute,
            "System.XmlElement.setAttribute" => ForgeXML::set_attribute,
            "System.XmlElement.set" => ForgeXML::set,
            "System.XmlElement.removeAttribute" => ForgeXML::remove_attribute,
            "System.XmlElement.attributes" => ForgeXML::attribute_names,
            "System.XmlElement.children" => ForgeXML::children,
            "System.XmlElement.find" => ForgeXML::find,
            "System.XmlElement.findAll" => ForgeXML::find_all,
            "System.XmlElement.add" => ForgeXML::add,
            "System.XmlElement.remove" => ForgeXML::remove,
            "System.XmlElement.innerText" => ForgeXML::inner_text,
            _ => return None,
        };
        Some(handler)
    }
}
