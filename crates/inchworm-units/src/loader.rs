use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use inchworm_dimensions::__private::topological_order;
use inchworm_dimensions::{DimRegistry, DimensionError};

use crate::{
    BaseDef, DeltaUnit, DerivedDef, PointDef, ScaleDef, System, Unit, UnitError, UnitRegistry,
    fold::lookup_key, parse::idents,
};

pub(crate) const SUPPORTED_SCHEMA: u32 = 1;

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UnitFile {
    /// Format version; checked against [`SUPPORTED_SCHEMA`].
    pub schema: u32,
    /// The `[registry]` table.
    pub registry: RegistryMeta,
    /// `[prefix.<family>]` entries.
    #[serde(default)]
    pub prefix: BTreeMap<String, BTreeMap<String, PrefixEntry>>,
    /// `[prefix_union]` entries.
    #[serde(default)]
    pub prefix_union: BTreeMap<String, Vec<String>>,
    /// `[base]` entries.
    #[serde(default)]
    pub base: BTreeMap<String, BaseEntry>,
    /// `[derived]` entries.
    #[serde(default)]
    pub derived: BTreeMap<String, DerivedEntry>,
    /// `[point]` entries.
    #[serde(default)]
    pub point: BTreeMap<String, PointEntry>,
    /// `[scale]` entries.
    #[serde(default)]
    pub scale: BTreeMap<String, ScaleEntry>,
    /// `[system.<name>]` entries.
    #[serde(default)]
    pub system: BTreeMap<String, SystemEntry>,
}

/// The `[registry]` table: metadata for a freshly built registry.
#[derive(Debug, serde::Deserialize)]
pub(crate) struct RegistryMeta {
    pub name: String,
    pub version: String,
    /// The system [`UnitRegistry::default_system`] returns, if any.
    #[serde(default)]
    pub default_system: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PrefixEntry {
    pub symbol: String,
    pub factor: f64,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BaseEntry {
    pub symbol: String,
    pub dimension: String,
    #[serde(default)]
    pub prefixes: Vec<String>,
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DerivedEntry {
    pub symbol: String,
    pub definition: String,
    #[serde(default)]
    pub prefixes: Vec<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PointEntry {
    pub symbol: String,
    pub delta: String,
    pub offset: f64,
    #[serde(default)]
    pub aliases: Vec<String>,
}

/// A `[system.<name>]` entry: unit expressions, parsed once every unit is loaded.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SystemEntry {
    /// The units that replace base units, one per axis.
    #[serde(default)]
    pub units: Vec<String>,
    /// The preferred units, one per dimension.
    #[serde(default)]
    pub preferred: Vec<String>,
}

/// A `[scale]` entry. `reference` and `zero` come together; a scale with neither is a root.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScaleEntry {
    pub symbol: String,
    /// A unit expression: the unit of a difference between two values on the scale.
    pub unit: String,
    /// The name, symbol, or an alias of the scale this one places its zero on.
    #[serde(default)]
    pub reference: Option<String>,
    /// The value on the reference scale, in the reference's unit, at this scale's zero.
    #[serde(default)]
    pub zero: Option<f64>,
    #[serde(default)]
    pub aliases: Vec<String>,
}

/// Deserializes `src` and checks its schema version.
fn parse_file(src: &str) -> Result<UnitFile, UnitError> {
    let file: UnitFile =
        toml::from_str(src).map_err(|e| UnitError::DefinitionFile(e.to_string()))?;
    if file.schema != SUPPORTED_SCHEMA {
        return Err(UnitError::DefinitionFile(format!(
            "unsupported schema {}; this version of inchworm-units only supports schema {SUPPORTED_SCHEMA}",
            file.schema
        )));
    }
    Ok(file)
}

/// Adds every prefix of `families` to `registry`, each in its family.
fn add_prefixes(
    registry: &mut UnitRegistry,
    families: &BTreeMap<String, BTreeMap<String, PrefixEntry>>,
) -> Result<(), UnitError> {
    for (family, prefixes) in families {
        for (name, prefix) in prefixes {
            registry.add_prefix(name, &prefix.symbol, prefix.factor, family)?;
        }
    }
    Ok(())
}

/// The prefix families `list` names, each named union replaced by its families.
fn expand_families<'a>(
    list: &'a [String],
    unions: &'a BTreeMap<String, Vec<String>>,
) -> Vec<&'a str> {
    list.iter()
        .flat_map(|item| match unions.get(item) {
            Some(families) => families.iter().map(String::as_str).collect(),
            None => vec![item.as_str()],
        })
        .collect()
}

/// Checks that no union shares a name with a family and that every union lists only families.
fn validate_unions(file: &UnitFile, registry: &str) -> Result<(), UnitError> {
    for (union, families) in &file.prefix_union {
        if file.prefix.contains_key(union) {
            return Err(UnitError::DuplicateName {
                name: union.clone(),
                registry: registry.into(),
            });
        }
        if let Some(family) = families.iter().find(|f| !file.prefix.contains_key(*f)) {
            return Err(UnitError::UnknownPrefixFamily {
                family: family.clone(),
                registry: registry.into(),
            });
        }
    }
    Ok(())
}

fn base_def(
    registry: &UnitRegistry,
    name: &str,
    entry: &BaseEntry,
    unions: &BTreeMap<String, Vec<String>>,
) -> Result<BaseDef, UnitError> {
    let Some(dimension) = registry.dims().get(&entry.dimension) else {
        return Err(UnitError::Dimension(DimensionError::UnknownDimension {
            name: entry.dimension.clone(),
            registry: registry.dims().name().into(),
        }));
    };
    let def = BaseDef::new(name, &entry.symbol, &dimension)
        .prefixes(&expand_families(&entry.prefixes, unions));
    let def = match entry.prefix.as_deref() {
        Some(prefix) => def.prefixed(prefix),
        None => def,
    };
    let def = entry
        .aliases
        .iter()
        .fold(def, |def, alias| def.alias(alias));
    Ok(def)
}

/// Adds every base unit of `bases` to `registry`, those of irreducible dimensions first.
///
/// A base unit of a compound dimension needs the base units of its other factors, so it can
/// rely only on irreducible ones, not on another compound base.
fn add_bases(
    registry: &mut UnitRegistry,
    bases: &BTreeMap<String, BaseEntry>,
    unions: &BTreeMap<String, Vec<String>>,
) -> Result<(), UnitError> {
    // Base units of irreducible dimensions first: a base unit of a compound dimension needs the
    // base units of its other factors. A compound base can therefore rely only on irreducible
    // ones, not on another compound base.
    let defs = bases
        .iter()
        .map(|(name, base)| base_def(registry, name, base, unions))
        .collect::<Result<Vec<_>, _>>()?;
    let (irreducible, compound): (Vec<_>, Vec<_>) = defs
        .into_iter()
        .partition(|def| def.dimension().is_irreducible());
    for def in irreducible.into_iter().chain(compound) {
        registry.add_base(def)?;
    }
    Ok(())
}

fn derived_def(
    name: &str,
    entry: &DerivedEntry,
    unions: &BTreeMap<String, Vec<String>>,
) -> DerivedDef {
    let def = DerivedDef::from_expr(name, &entry.symbol, &entry.definition)
        .prefixes(&expand_families(&entry.prefixes, unions));
    entry
        .aliases
        .iter()
        .fold(def, |def, alias| def.alias(alias))
}

/// `expr` parsed in `registry`, which must give a delta unit.
fn delta_unit(registry: &UnitRegistry, expr: &str) -> Result<DeltaUnit, UnitError> {
    match registry.parse(expr)? {
        Unit::Delta(delta) => Ok(delta),
        Unit::Point(point) => Err(UnitError::NotComposable {
            name: point.name().into(),
        }),
    }
}

fn point_def(
    registry: &UnitRegistry,
    name: &str,
    entry: &PointEntry,
) -> Result<PointDef, UnitError> {
    let delta = delta_unit(registry, &entry.delta)?;
    let def = PointDef::new(name, &entry.symbol, &delta, entry.offset);
    Ok(entry
        .aliases
        .iter()
        .fold(def, |def, alias| def.alias(alias)))
}

enum Pending<'a> {
    Derived(&'a DerivedEntry),
    Point(&'a PointEntry),
}

impl Pending<'_> {
    fn symbol(&self) -> &str {
        match self {
            Pending::Derived(e) => &e.symbol,
            Pending::Point(e) => &e.symbol,
        }
    }

    fn aliases(&self) -> &[String] {
        match self {
            Pending::Derived(e) => &e.aliases,
            Pending::Point(e) => &e.aliases,
        }
    }

    fn source(&self) -> &str {
        match self {
            Pending::Derived(e) => &e.definition,
            Pending::Point(e) => &e.delta,
        }
    }
}

/// The pending entry `ident` refers to, if any, following, `resolve_ident`'s order.
fn dependency<'a>(
    ident: &str,
    index: &HashMap<String, &'a str>,
    prefixes: &HashSet<String>,
    registry: &UnitRegistry,
) -> Option<&'a str> {
    if let Some(&name) = index.get(lookup_key(ident).as_ref()) {
        return Some(name);
    }
    if registry.get(ident).is_some() {
        return None;
    }
    ident
        .char_indices()
        .rev()
        .filter(|&(split, _)| split > 0)
        .find_map(|(split, _)| {
            let (prefix, stem) = ident.split_at(split);
            if !prefixes.contains(lookup_key(prefix).as_ref()) {
                return None;
            }
            index.get(lookup_key(stem).as_ref()).copied()
        })
}

/// Every identifier of `entries` (name, symbol, aliases), look-alikes folded, mapped to its
/// entry's name.
///
/// # Errors
///
/// Returns [`UnitError::DuplicateName`] if two entries share an identifier.
fn identifier_index<'a>(
    entries: impl IntoIterator<Item = (&'a str, &'a str, &'a [String])>,
    registry: &str,
) -> Result<HashMap<String, &'a str>, UnitError> {
    let mut index = HashMap::new();
    for (name, symbol, aliases) in entries {
        let idents = [name, symbol]
            .into_iter()
            .chain(aliases.iter().map(String::as_str));
        for ident in idents {
            if let Some(other) = index.insert(lookup_key(ident).into_owned(), name)
                && other != name
            {
                return Err(UnitError::DuplicateName {
                    name: ident.into(),
                    registry: registry.into(),
                });
            }
        }
    }
    Ok(index)
}

/// Adds every derived and point unit of `file` to `registry`, each after the units its
/// definition refers to.
fn add_units(registry: &mut UnitRegistry, file: &UnitFile) -> Result<(), UnitError> {
    let entries = file
        .derived
        .iter()
        .map(|(name, e)| (name, Pending::Derived(e)))
        .chain(file.point.iter().map(|(name, e)| (name, Pending::Point(e))));
    let mut pending: HashMap<&str, Pending> = HashMap::new();
    for (name, entry) in entries {
        if pending.insert(name, entry).is_some() {
            return Err(UnitError::DuplicateName {
                name: name.into(),
                registry: registry.name().into(),
            });
        }
    }
    let entries = pending
        .iter()
        .map(|(&name, entry)| (name, entry.symbol(), entry.aliases()));
    let index = identifier_index(entries, registry.name())?;
    let prefixes: HashSet<String> = file
        .prefix
        .values()
        .flatten()
        .flat_map(|(name, prefix)| [name.as_str(), prefix.symbol.as_str()])
        .map(|ident| lookup_key(ident).into_owned())
        .collect();
    let graph: HashMap<String, Vec<String>> = pending
        .iter()
        .map(|(&name, entry)| {
            let deps = idents(entry.source())
                .iter()
                .filter_map(|ident| dependency(ident, &index, &prefixes, registry))
                .map(str::to_string)
                .collect();
            (name.to_string(), deps)
        })
        .collect();
    let order = topological_order(&graph).map_err(|names| UnitError::CyclicDefinition { names })?;
    for name in order {
        match pending[name.as_str()] {
            Pending::Derived(entry) => {
                registry.add_derived(derived_def(&name, entry, &file.prefix_union))?;
            }
            Pending::Point(entry) => {
                registry.add_point(point_def(registry, &name, entry)?)?;
            }
        }
    }
    Ok(())
}

/// The definition of the scale `name`. The scale `entry` refers to must already be registered.
///
/// # Errors
///
/// Returns [`UnitError::DefinitionFile`] if `entry` has a `reference` without a `zero`, or a
/// `zero` without a `reference`.
/// Returns [`UnitError::UnknownScale`] if `reference` names no registered scale.
/// Returns any error of parsing `unit`, such as [`UnitError::UnknownUnit`].
fn scale_def(
    registry: &UnitRegistry,
    name: &str,
    entry: &ScaleEntry,
) -> Result<ScaleDef, UnitError> {
    let unit = delta_unit(registry, &entry.unit)?;
    let def = match (entry.reference.as_deref(), entry.zero) {
        (None, None) => ScaleDef::root(name, &entry.symbol, &unit),
        (Some(reference), Some(zero)) => {
            let Some(reference_scale) = registry.scale(reference) else {
                return Err(UnitError::UnknownScale {
                    name: reference.into(),
                    registry: registry.name().into(),
                });
            };
            ScaleDef::new(name, &entry.symbol, &unit, &reference_scale, zero)
        }
        (Some(_), None) => {
            return Err(UnitError::DefinitionFile(format!(
                "scale `{name}` has a `reference` and no `zero`: give both, or neither for a root"
            )));
        }
        (None, Some(_)) => {
            return Err(UnitError::DefinitionFile(format!(
                "scale `{name}` has a `zero` and no `reference`: give both, or neither for a root"
            )));
        }
    };
    Ok(entry
        .aliases
        .iter()
        .fold(def, |def, alias| def.alias(alias)))
}

/// The names of `scales`, each after the scale its `reference` names.
///
/// A `reference` that names no scale of the file puts its scale after nothing: defining the
/// scale reports it.
///
/// # Errors
///
/// Returns [`UnitError::DuplicateName`] if two entries share an identifier, look-alikes folded.
/// Returns [`UnitError::CyclicDefinition`] if scales refer to each other in a cycle.
fn scale_order(
    scales: &BTreeMap<String, ScaleEntry>,
    registry: &str,
) -> Result<Vec<String>, UnitError> {
    let entries = scales.iter().map(|(name, entry)| {
        (
            name.as_str(),
            entry.symbol.as_str(),
            entry.aliases.as_slice(),
        )
    });
    let index = identifier_index(entries, registry)?;
    let graph = scales
        .iter()
        .map(|(name, entry)| {
            let referred = entry
                .reference
                .as_deref()
                .and_then(|reference| index.get(lookup_key(reference).as_ref()))
                .map(|&referred| referred.to_string());
            (name.clone(), referred.into_iter().collect())
        })
        .collect();
    topological_order(&graph).map_err(|names| UnitError::CyclicDefinition { names })
}

/// Adds every scale of `scales` to `registry`, each after the scale its `reference` names.
///
/// # Errors
///
/// Returns any error of [`scale_order`], [`scale_def`], or
/// [`add_scale`](UnitRegistry::add_scale).
fn add_scales(
    registry: &mut UnitRegistry,
    scales: &BTreeMap<String, ScaleEntry>,
) -> Result<(), UnitError> {
    for name in scale_order(scales, registry.name())? {
        let def = scale_def(registry, &name, &scales[&name])?;
        registry.add_scale(def)?;
    }
    Ok(())
}

fn system(registry: &UnitRegistry, name: &str, entry: &SystemEntry) -> Result<System, UnitError> {
    let mut system = System::new(name);
    for unit in entry.units.iter() {
        system = system.unit(&delta_unit(registry, unit)?);
    }
    for preferred in entry.preferred.iter() {
        system = system.preferred(&delta_unit(registry, preferred)?);
    }
    Ok(system)
}

/// Adds every system of `systems` to `registry`, then sets `default_system`, if given, as the
/// default.
fn add_systems(
    registry: &mut UnitRegistry,
    systems: &BTreeMap<String, SystemEntry>,
    default_system: Option<&str>,
) -> Result<(), UnitError> {
    for (name, entry) in systems {
        registry.add_system(system(registry, name, entry)?)?;
    }
    if let Some(name) = default_system {
        registry.set_default_system(name)?;
    }
    Ok(())
}

/// Builds a new registry, owning `dims`, from the definition file `src`.
pub(crate) fn load_registry(
    src: &str,
    dims: impl Into<Arc<DimRegistry>>,
) -> Result<UnitRegistry, UnitError> {
    let file = parse_file(src)?;
    let mut ureg =
        UnitRegistry::new_with_meta(&file.registry.name, &file.registry.version, dims.into());
    add_prefixes(&mut ureg, &file.prefix)?;
    validate_unions(&file, ureg.name())?;
    add_bases(&mut ureg, &file.base, &file.prefix_union)?;
    add_units(&mut ureg, &file)?;
    add_scales(&mut ureg, &file.scale)?;
    add_systems(
        &mut ureg,
        &file.system,
        file.registry.default_system.as_deref(),
    )?;
    Ok(ureg)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = r#"schema = 1

    [registry]
    name = "test-ureg"
    version = "0.1.0"
    "#;

    mod parse_file {
        use super::*;

        #[test]
        fn parses_keyed_sections() {
            let src = format!(
                r#"{HEADER}
                [prefix.si]
                kilo = {{ symbol = "k", factor = 1e3 }}

                [base]
                gram = {{ symbol = "g", dimension = "mass", prefixes = ["si"], prefix = "kilo", aliases = ["gramme"] }}

                [derived]
                hour = {{ symbol = "h", definition = "3600 s", aliases = ["hr"] }}

                [point]
                degree_Celsius = {{ symbol = "degC", delta = "K", offset = 273.15, aliases = ["celsius"] }}

                [scale]
                above_airfield = {{ symbol = "aal", unit = "ft", reference = "altitude", zero = 250.0, aliases = ["height"] }}
                "#
            );
            let file = parse_file(&src).unwrap();
            assert_eq!(file.registry.name, "test-ureg");
            assert_eq!(file.registry.version, "0.1.0");

            let kilo = &file.prefix["si"]["kilo"];
            assert_eq!(kilo.symbol, "k");
            assert_eq!(kilo.factor, 1e3);

            let gram = &file.base["gram"];
            assert_eq!(gram.symbol, "g");
            assert_eq!(gram.dimension, "mass");
            assert_eq!(gram.prefixes, ["si"]);
            assert_eq!(gram.prefix.as_deref(), Some("kilo"));
            assert_eq!(gram.aliases, ["gramme"]);

            let hour = &file.derived["hour"];
            assert_eq!(hour.symbol, "h");
            assert_eq!(hour.definition, "3600 s");
            assert_eq!(hour.aliases, ["hr"]);

            let celsius = &file.point["degree_Celsius"];
            assert_eq!(celsius.symbol, "degC");
            assert_eq!(celsius.delta, "K");
            assert_eq!(celsius.offset, 273.15);
            assert_eq!(celsius.aliases, ["celsius"]);

            let above_airfield = &file.scale["above_airfield"];
            assert_eq!(above_airfield.symbol, "aal");
            assert_eq!(above_airfield.unit, "ft");
            assert_eq!(above_airfield.reference.as_deref(), Some("altitude"));
            assert_eq!(above_airfield.zero, Some(250.0));
            assert_eq!(above_airfield.aliases, ["height"]);
        }

        #[test]
        fn optional_fields_default() {
            let src = format!(
                r#"{HEADER}
                [base]
                meter = {{ symbol = "m", dimension = "length" }}

                [derived]
                hour = {{ symbol = "h", definition = "3600 s" }}

                [point]
                degree_Celsius = {{ symbol = "degC", delta = "K", offset = 273.15 }}

                [scale]
                altitude = {{ symbol = "alt", unit = "m" }}
                "#
            );
            let file = parse_file(&src).unwrap();
            let meter = &file.base["meter"];
            assert!(meter.prefixes.is_empty());
            assert!(meter.prefix.is_none());
            assert!(meter.aliases.is_empty());
            let hour = &file.derived["hour"];
            assert!(hour.prefixes.is_empty());
            assert!(hour.aliases.is_empty());
            assert!(file.point["degree_Celsius"].aliases.is_empty());
            let altitude = &file.scale["altitude"];
            assert!(altitude.reference.is_none());
            assert!(altitude.zero.is_none());
            assert!(altitude.aliases.is_empty());
        }

        #[test]
        fn missing_sections_are_empty() {
            let file = parse_file(HEADER).unwrap();
            assert!(file.prefix.is_empty());
            assert!(file.base.is_empty());
            assert!(file.derived.is_empty());
            assert!(file.point.is_empty());
            assert!(file.scale.is_empty());
            assert!(file.system.is_empty());
        }

        #[test]
        fn rejects_unknown_field() {
            let cases = [
                r#"[base]
                meter = { symbol = "m", dimension = "length", prefixible = true }"#,
                // The factor belongs in the definition string: there is no `scale` field.
                r#"[derived]
                hour = { symbol = "h", definition = "s", scale = 3600.0 }"#,
                r#"[point]
                degC = { symbol = "degC", delta = "K", offset = 273.15, origin = 0.0 }"#,
                r#"[unit]
                meter = { symbol = "m" }"#,
                r#"[scale]
                altitude = { symbol = "alt", unit = "m", offset = 0.0 }"#,
            ];
            for body in cases {
                let src = format!("{HEADER}\n{body}\n");
                assert!(
                    matches!(parse_file(&src), Err(UnitError::DefinitionFile(_))),
                    "{body}"
                );
            }
        }

        #[test]
        fn rejects_missing_required_field() {
            let cases = [
                r#"[prefix]
                kilo = { symbol = "k" }"#, // no factor
                r#"[base]
                meter = { symbol = "m" }"#, // no dimension
                r#"[point]
                degC = { symbol = "degC", delta = "K" }"#, // no offset
                r#"[scale]
                altitude = { symbol = "alt" }"#, // no unit
            ];
            for body in cases {
                let src = format!("{HEADER}\n{body}\n");
                assert!(
                    matches!(parse_file(&src), Err(UnitError::DefinitionFile(_))),
                    "{body}"
                );
            }
        }

        #[test]
        fn rejects_missing_registry() {
            let src = r#"schema = 1
            "#;
            let err = parse_file(src).unwrap_err();
            assert!(matches!(&err, UnitError::DefinitionFile(_)));
        }

        #[test]
        fn rejects_unsupported_schema() {
            let src = r#"schema = 0

            [registry]
            name = "test-ureg"
            version = "0.1.0"
            "#;
            let UnitError::DefinitionFile(message) = parse_file(src).unwrap_err() else {
                panic!("not a DefinitionFile error")
            };
            assert!(message.contains("unsupported schema 0"));
        }
    }

    mod load_registry {
        use super::*;
        use crate::test_utils::{assert_close, assert_expands_to, errors_match};

        /// Dimensions `length`, `mass`, `time`, and `temperature`.
        fn dims() -> DimRegistry {
            let mut dims = DimRegistry::new("test-reg");
            for name in ["length", "mass", "time", "temperature"] {
                dims.add_base(name).unwrap();
            }
            dims
        }

        /// Loads `body` (the sections) under the shared header.
        fn load(body: &str) -> Result<UnitRegistry, UnitError> {
            load_registry(&format!("{HEADER}\n{body}\n"), dims())
        }

        /// The error loading `body` fails with.
        fn load_err(body: &str) -> UnitError {
            load(body).err().expect("the load should fail")
        }

        fn duplicate(name: &str) -> UnitError {
            UnitError::DuplicateName {
                name: name.into(),
                registry: "test-ureg".into(),
            }
        }

        #[test]
        fn build_registry_from_file() {
            let ureg = load(
                r#"
                [prefix.si]
                kilo = { symbol = "k", factor = 1e3 }

                [base]
                meter = { symbol = "m", dimension = "length", prefixes = ["si"], aliases = ["metre"] }
                gram = { symbol = "g", dimension = "mass", prefixes = ["si"], prefix = "kilo" }
                second = { symbol = "s", dimension = "time", prefixes = ["si"] }
                kelvin = { symbol = "K", dimension = "temperature" }

                [derived]
                joule = { symbol = "J", definition = "kg m^2 / s^2", prefixes = ["si"] }

                [point]
                degree_Celsius = { symbol = "degC", delta = "K", offset = 273.15 }
                "#,
            )
            .unwrap();
            assert_eq!(ureg.name(), "test-ureg");
            assert_eq!(ureg.version(), "0.1.0");
            assert_expands_to(&ureg, "metre", 1.0, "m");
            assert_expands_to(&ureg, "g", 1e-3, "kg");
            assert_expands_to(&ureg, "kJ", 1e3, "kg*m^2/s^2");
            let celsius = ureg.parse("degC").unwrap();
            let kelvin = ureg.parse("K").unwrap();
            assert_close(celsius.converter_to(&kelvin).unwrap().apply(0.0), 273.15);
        }

        #[test]
        fn resolves_forward_references() {
            // `hour` sorts before `minute`, but needs it.
            let ureg = load(
                r#"
                [base]
                second = { symbol = "s", dimension = "time" }

                [derived]
                hour = { symbol = "h", definition = "60 min" }
                minute = { symbol = "min", definition = "60 s" }
                "#,
            )
            .unwrap();
            assert_expands_to(&ureg, "h", 3600.0, "s");
        }

        #[test]
        fn forward_reference_is_not_shadowed_by_prefixed_form() {
            // Before `minute` exists, `min` would resolve as milli-inch: `hour` must wait for it.
            let ureg = load(
                r#"
                [prefix.si]
                milli = { symbol = "m", factor = 1e-3 }

                [base]
                second = { symbol = "s", dimension = "time" }
                inch = { symbol = "in", dimension = "length", prefixes = ["si"] }

                [derived]
                hour = { symbol = "h", definition = "60 min" }
                minute = { symbol = "min", definition = "60 s" }
                "#,
            )
            .unwrap();
            assert_expands_to(&ureg, "h", 3600.0, "s");
        }

        #[test]
        fn resolves_prefixed_forward_reference() {
            // `big` sorts before `foo`, and refers to it through a prefix.
            let ureg = load(
                r#"
                [prefix.si]
                kilo = { symbol = "k", factor = 1e3 }

                [base]
                meter = { symbol = "m", dimension = "length" }

                [derived]
                big = { symbol = "big", definition = "2 kfoo" }
                foo = { symbol = "foo", definition = "3 m", prefixes = ["si"] }
                "#,
            )
            .unwrap();
            assert_expands_to(&ureg, "big", 6000.0, "m");
        }

        #[test]
        fn rejects_cycles() {
            let cases = [
                (
                    r#"
                    [derived]
                    a = { symbol = "a", definition = "2 b" }
                    b = { symbol = "b", definition = "3 a" }
                    "#,
                    vec!["a", "b"],
                ),
                (
                    r#"
                    [derived]
                    c = { symbol = "c", definition = "2 c" }
                    "#,
                    vec!["c"],
                ),
            ];
            for (body, names) in cases {
                let actual = load_err(body);
                let expected = UnitError::CyclicDefinition {
                    names: names.into_iter().map(String::from).collect(),
                };
                assert!(errors_match(&actual, &expected), "{actual:?}");
            }
        }

        #[test]
        fn reports_unknown_unit() {
            let actual = load_err(
                r#"
                [derived]
                x = { symbol = "x", definition = "2 parsec" }
                "#,
            );
            let expected = UnitError::UnknownUnit {
                name: "parsec".into(),
                registry: "test-ureg".into(),
            };
            assert!(errors_match(&actual, &expected), "{actual:?}");
        }

        #[test]
        fn rejects_unknown_dimension() {
            let actual = load_err(
                r#"
                [base]
                meter = { symbol = "m", dimension = "nope" }
                "#,
            );
            let expected = UnitError::Dimension(DimensionError::UnknownDimension {
                name: "nope".into(),
                registry: "test-reg".into(),
            });
            assert!(errors_match(&actual, &expected), "{actual:?}");
        }

        #[test]
        fn rejects_duplicates_across_sections() {
            let cases = [
                // Caught by `add_derived`: the base is already registered.
                r#"
                [base]
                meter = { symbol = "m", dimension = "length" }

                [derived]
                meter = { symbol = "M2", definition = "2 m" }
                "#,
                // Caught by the loader: both are pending.
                r#"
                [base]
                kelvin = { symbol = "K", dimension = "temperature" }

                [derived]
                meter = { symbol = "M2", definition = "2 K" }

                [point]
                meter = { symbol = "M3", delta = "K", offset = 1.0 }
                "#,
            ];
            for body in cases {
                let actual = load_err(body);
                assert!(errors_match(&actual, &duplicate("meter")), "{actual:?}");
            }
        }

        #[test]
        fn rejects_identifier_shared_by_two_entries() {
            let actual = load_err(
                r#"
                [base]
                meter = { symbol = "m", dimension = "length" }

                [derived]
                a = { symbol = "s1", definition = "2 m" }
                b = { symbol = "s2", definition = "3 m", aliases = ["s1"] }
                "#,
            );
            assert!(errors_match(&actual, &duplicate("s1")), "{actual:?}");
        }

        #[test]
        fn rejects_point_delta_that_is_a_point() {
            let actual = load_err(
                r#"
                [base]
                kelvin = { symbol = "K", dimension = "temperature" }

                [point]
                degree_Celsius = { symbol = "degC", delta = "K", offset = 273.15 }
                weird = { symbol = "w", delta = "degC", offset = 1.0 }
                "#,
            );
            let expected = UnitError::NotComposable {
                name: "degree_Celsius".into(),
            };
            assert!(errors_match(&actual, &expected), "{actual:?}");
        }

        #[test]
        fn adds_compound_bases_after_the_bases_of_their_factors() {
            let mut dims = dims();
            dims.add_derived_expr("force", "mass * length / time^2")
                .unwrap();
            // `newton` sorts before `second`, whose base unit it needs.
            let src = format!(
                "{HEADER}\n{}\n",
                r#"
                [base]
                meter = { symbol = "m", dimension = "length" }
                newton = { symbol = "N", dimension = "force" }
                second = { symbol = "s", dimension = "time" }
                "#
            );
            let ureg = load_registry(&src, dims).unwrap();
            assert!(ureg.get("N").is_some());
        }

        #[test]
        fn expands_a_named_union_of_prefix_families() {
            let ureg = load(
                r#"
                [prefix.multiple]
                kilo = { symbol = "k", factor = 1e3 }
                [prefix.submultiple]
                milli = { symbol = "m", factor = 1e-3 }
                [prefix_union]
                both = ["multiple", "submultiple"]
                [base]
                meter = { symbol = "m", dimension = "length", prefixes = ["both"] }
                second = { symbol = "s", dimension = "time", prefixes = ["multiple"] }
                "#,
            )
            .unwrap();
            assert_expands_to(&ureg, "km", 1e3, "m");
            assert_expands_to(&ureg, "mm", 1e-3, "m");
            assert_expands_to(&ureg, "ks", 1e3, "s");
            let actual = ureg.parse("ms").unwrap_err();
            let expected = UnitError::PrefixNotAccepted {
                prefix: "milli".into(),
                family: "submultiple".into(),
                unit: "second".into(),
                registry: "test-ureg".into(),
            };
            assert!(errors_match(&actual, &expected), "{actual:?}");
        }

        #[test]
        fn rejects_union_named_like_a_family() {
            let actual = load_err(
                r#"
                [prefix.multiple]
                kilo = { symbol = "k", factor = 1e3 }
                [prefix_union]
                multiple = ["multiple"]
                "#,
            );
            assert!(errors_match(&actual, &duplicate("multiple")), "{actual:?}");
        }

        #[test]
        fn rejects_union_of_unknown_family() {
            let actual = load_err(
                r#"
                [prefix.multiple]
                kilo = { symbol = "k", factor = 1e3 }
                [prefix_union]
                all = ["multiple", "binary"]
                "#,
            );
            let expected = UnitError::UnknownPrefixFamily {
                family: "binary".into(),
                registry: "test-ureg".into(),
            };
            assert!(errors_match(&actual, &expected), "{actual:?}");
        }

        /// The source of a registry with base units `m` (taking `si`), `g` (as `kg`) and `s`,
        /// the prefixes kilo and centi, the derived unit `dyn`, and `extra` (a system section,
        /// say), with `default_system` in `[registry]` if given.
        fn with_systems(default_system: Option<&str>, extra: &str) -> String {
            let default = default_system
                .map(|name| format!("default_system = \"{name}\""))
                .unwrap_or_default();
            format!(
                r#"schema = 1

                [registry]
                name = "test-ureg"
                version = "0.1.0"
                {default}

                [prefix.si]
                kilo = {{ symbol = "k", factor = 1e3 }}
                centi = {{ symbol = "c", factor = 1e-2 }}

                [base]
                meter = {{ symbol = "m", dimension = "length", prefixes = ["si"] }}
                gram = {{ symbol = "g", dimension = "mass", prefixes = ["si"], prefix = "kilo" }}
                second = {{ symbol = "s", dimension = "time" }}

                [derived]
                dyne = {{ symbol = "dyn", definition = "1e-5 kg m / s^2" }}

                {extra}
                "#
            )
        }

        #[test]
        fn loads_systems_and_the_default() {
            let src = with_systems(
                Some("CGS"),
                r#"
                [system.CGS]
                units = ["cm", "g", "s"]
                preferred = ["dyn"]
                "#,
            );
            let ureg = load_registry(&src, dims()).unwrap();
            let cgs = ureg.default_system().unwrap();
            assert_eq!(cgs.name(), "CGS");
            assert_eq!(cgs.units().len(), 3);
            assert_eq!(cgs.preferred_units().len(), 1);
        }

        #[test]
        fn has_no_default_system_unless_named() {
            let src = with_systems(None, "[system.CGS]\nunits = [\"cm\"]");
            let ureg = load_registry(&src, dims()).unwrap();
            assert!(ureg.system("CGS").is_some());
            assert!(ureg.default_system().is_none());
        }

        #[test]
        fn rejects_unknown_default_system() {
            let src = with_systems(Some("SI"), "");
            let actual = load_registry(&src, dims())
                .err()
                .expect("the load should fail");
            let expected = UnitError::UnknownSystem {
                name: "SI".into(),
                registry: "test-ureg".into(),
            };
            assert!(errors_match(&actual, &expected), "{actual:?}");
        }

        #[test]
        fn rejects_unknown_unit_in_a_system() {
            let src = with_systems(None, "[system.CGS]\nunits = [\"inch\"]");
            let actual = load_registry(&src, dims())
                .err()
                .expect("the load should fail");
            let expected = UnitError::UnknownUnit {
                name: "inch".into(),
                registry: "test-ureg".into(),
            };
            assert!(errors_match(&actual, &expected), "{actual:?}");
        }

        /// `m`, `s`, and `ft`, the units of the scale tests.
        const LENGTHS: &str = r#"
[base]
meter = { symbol = "m", dimension = "length" }
second = { symbol = "s", dimension = "time" }

[derived]
foot = { symbol = "ft", definition = "0.3048 m" }
"#;

        /// Loads the `[scale]` entries `scales` with the units of [`LENGTHS`].
        fn load_scales(scales: &str) -> Result<UnitRegistry, UnitError> {
            load(&format!("{LENGTHS}\n[scale]\n{scales}"))
        }

        /// The error loading the `[scale]` entries `scales` fails with.
        fn load_scales_err(scales: &str) -> UnitError {
            load_scales(scales).err().expect("the load should fail")
        }

        #[test]
        fn loads_scales() {
            let ureg = load_scales(
                r#"
        altitude = { symbol = "alt", unit = "m", aliases = ["elevation"] }
        above_airfield = { symbol = "aal", unit = "ft", reference = "altitude", zero = 250.0 }
        "#,
            )
            .unwrap();
            let altitude = ureg.scale("elevation").unwrap();
            assert_eq!(altitude.name(), "altitude");
            assert_eq!(altitude.symbol(), "alt");
            assert!(altitude.is_root());
            let above_airfield = ureg.scale("aal").unwrap();
            assert_eq!(above_airfield.unit(), &delta_unit(&ureg, "ft").unwrap());
            assert_eq!(above_airfield.reference(), Some(altitude.clone()));
            assert_eq!(above_airfield.zero(), Some(250.0));
            // 100 ft above the airfield is 30.48 m above it, so 280.48 m of altitude.
            let converter = above_airfield.converter_to(&altitude).unwrap();
            assert_close(converter.apply(100.0), 280.48);
        }

        #[test]
        fn adds_each_scale_after_its_reference() {
            // Alphabetical order is the reverse of the order the scales must be added in.
            let ureg = load_scales(
                r#"
        a_above_tower = { symbol = "atw", unit = "m", reference = "b_above_airfield", zero = 100.0 }
        b_above_airfield = { symbol = "aal", unit = "ft", reference = "c_altitude", zero = 250.0 }
        c_altitude = { symbol = "alt", unit = "m" }
        "#,
            )
            .unwrap();
            let above_tower = ureg.scale("atw").unwrap();
            let altitude = ureg.scale("alt").unwrap();
            // 20 m above the tower's zero, which is at 280.48 m of altitude.
            let converter = above_tower.converter_to(&altitude).unwrap();
            assert_close(converter.apply(20.0), 300.48);
        }

        #[test]
        fn reference_may_be_a_symbol_or_an_alias() {
            for reference in ["alt", "elevation"] {
                let ureg = load_scales(&format!(
            r#"
            altitude = {{ symbol = "alt", unit = "m", aliases = ["elevation"] }}
            above_airfield = {{ symbol = "aal", unit = "ft", reference = "{reference}", zero = 250.0 }}
            "#
        ))
        .unwrap();
                let above_airfield = ureg.scale("above_airfield").unwrap();
                assert_eq!(
                    above_airfield.reference(),
                    ureg.scale("altitude"),
                    "{reference}"
                );
            }
        }

        #[test]
        fn rejects_unknown_reference() {
            // `m` is a unit: a reference names a scale.
            for reference in ["depth", "m"] {
                let actual = load_scales_err(&format!(
                    r#"
            above_airfield = {{ symbol = "aal", unit = "ft", reference = "{reference}", zero = 250.0 }}
            "#
                ));
                let expected = UnitError::UnknownScale {
                    name: reference.into(),
                    registry: "test-ureg".into(),
                };
                assert!(errors_match(&actual, &expected), "{actual:?}");
            }
        }

        #[test]
        fn rejects_scale_cycles() {
            let cases = [
                (
                    r#"
            a = { symbol = "a", unit = "m", reference = "b", zero = 1.0 }
            b = { symbol = "b", unit = "m", reference = "a", zero = 1.0 }
            "#,
                    vec!["a", "b"],
                ),
                (
                    r#"
            c = { symbol = "c", unit = "m", reference = "c", zero = 1.0 }
            "#,
                    vec!["c"],
                ),
            ];
            for (scales, names) in cases {
                let actual = load_scales_err(scales);
                let expected = UnitError::CyclicDefinition {
                    names: names.into_iter().map(String::from).collect(),
                };
                assert!(errors_match(&actual, &expected), "{actual:?}");
            }
        }

        #[test]
        fn rejects_reference_and_zero_given_alone() {
            let cases = [
                r#"
        altitude = { symbol = "alt", unit = "m" }
        above_airfield = { symbol = "aal", unit = "ft", reference = "altitude" }
        "#,
                r#"
        above_airfield = { symbol = "aal", unit = "ft", zero = 250.0 }
        "#,
            ];
            for scales in cases {
                let UnitError::DefinitionFile(message) = load_scales_err(scales) else {
                    panic!("not a DefinitionFile error: {scales}")
                };
                assert!(message.contains("above_airfield"), "{message}");
            }
        }

        #[test]
        fn reports_unknown_unit_of_a_scale() {
            let actual = load_scales_err(
                r#"
        altitude = { symbol = "alt", unit = "parsec" }
        "#,
            );
            let expected = UnitError::UnknownUnit {
                name: "parsec".into(),
                registry: "test-ureg".into(),
            };
            assert!(errors_match(&actual, &expected), "{actual:?}");
        }

        #[test]
        fn rejects_non_finite_zero() {
            let actual = load_scales_err(
                r#"
        altitude = { symbol = "alt", unit = "m" }
        above_airfield = { symbol = "aal", unit = "ft", reference = "altitude", zero = inf }
        "#,
            );
            let expected = UnitError::NonFiniteZero {
                name: "above_airfield".into(),
                registry: "test-ureg".into(),
                zero: f64::INFINITY,
            };
            assert!(errors_match(&actual, &expected), "{actual:?}");
        }

        #[test]
        fn rejects_unit_incompatible_with_the_reference() {
            let actual = load_scales_err(
                r#"
        altitude = { symbol = "alt", unit = "m" }
        elapsed = { symbol = "el", unit = "s", reference = "altitude", zero = 0.0 }
        "#,
            );
            assert!(
                matches!(actual, UnitError::IncompatibleDimensions { .. }),
                "{actual:?}"
            );
        }

        #[test]
        fn scale_may_share_its_key_and_symbol_with_its_unit() {
            let ureg = load_scales(
                r#"
        foot = { symbol = "ft", unit = "ft" }
        "#,
            )
            .unwrap();
            let foot = delta_unit(&ureg, "ft").unwrap();
            assert_eq!(ureg.scale("foot").unwrap().unit(), &foot);
            assert_eq!(ureg.scale("ft").unwrap().unit(), &foot);
        }

        #[test]
        fn rejects_scale_taking_an_identifier_of_another_unit() {
            let actual = load_scales_err(
                r#"
        foot = { symbol = "ft", unit = "m" }
        "#,
            );
            assert!(errors_match(&actual, &duplicate("foot")), "{actual:?}");
        }

        #[test]
        fn rejects_identifier_shared_by_two_scales() {
            let actual = load_scales_err(
                r#"
        altitude = { symbol = "alt", unit = "m" }
        depth = { symbol = "dep", unit = "m", aliases = ["alt"] }
        "#,
            );
            assert!(errors_match(&actual, &duplicate("alt")), "{actual:?}");
        }
    }
}
