//! Unit definitions: what to register, built before calling the registry's `add_*` methods.

use inchworm_dimensions::Dimension;

use crate::{DeltaUnit, Scale};

/// The definition of a base unit, for [`UnitRegistry::add_base`](crate::UnitRegistry::add_base).
#[derive(Debug, Clone)]
pub struct BaseDef {
    name: Box<str>,
    symbol: Box<str>,
    dimension: Dimension,
    prefix_families: Vec<Box<str>>,
    prefix: Option<Box<str>>,
    aliases: Vec<Box<str>>,
}

impl BaseDef {
    /// A base unit named `name`/`symbol`, the reference unit of `dimension` (irreducible, or
    /// compound as described in [`UnitRegistry::add_base`](crate::UnitRegistry::add_base));
    /// not prefixable.
    #[must_use]
    pub fn new(name: &str, symbol: &str, dimension: &Dimension) -> Self {
        Self {
            name: name.into(),
            symbol: symbol.into(),
            dimension: dimension.clone(),
            prefix_families: Vec::new(),
            prefix: None,
            aliases: Vec::new(),
        }
    }

    /// The prefix families the unit takes, as a union (`km` from `m` when the family of
    /// `kilo` is listed). Default: none.
    #[must_use]
    pub fn prefixes(self, families: &[&str]) -> Self {
        let prefix_families = families.iter().map(|&family| family.into()).collect();
        Self {
            prefix_families,
            ..self
        }
    }

    /// Registers the prefixed form (`kilogram`/`kg` for prefix `kilo`) as the base unit, and the
    /// unit named in [`new`](Self::new) as its stem (`gram := 1e-3 × kilogram`).
    ///
    /// [`prefixes`](Self::prefixes) and [`alias`](Self::alias) apply to the stem; the base
    /// itself never takes prefixes, since prefixes don't stack.
    #[must_use]
    pub fn prefixed(self, prefix: &str) -> Self {
        Self {
            prefix: Some(prefix.into()),
            ..self
        }
    }

    /// Adds `alias`: another identifier for this unit (`metre` for `meter`). It resolves like
    /// the name, takes prefixes when the unit is [`prefixes`](Self::prefixes) (`kilometre`),
    /// and is never displayed. Repeatable.
    /// On a prefixed base, aliases belong to the unit named in [`new`](Self::new),
    /// like [`prefixes`](Self::prefixes).
    #[must_use]
    pub fn alias(mut self, alias: &str) -> Self {
        self.aliases.push(alias.into());
        self
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn symbol(&self) -> &str {
        &self.symbol
    }

    pub(crate) fn dimension(&self) -> &Dimension {
        &self.dimension
    }

    pub(crate) fn prefix_families(&self) -> &[Box<str>] {
        &self.prefix_families
    }

    pub(crate) fn prefix(&self) -> Option<&str> {
        self.prefix.as_deref()
    }

    pub(crate) fn aliases(&self) -> &[Box<str>] {
        &self.aliases
    }
}

/// What a derived unit is defined as: a unit already built, or an expression parsed when added.
#[derive(Debug, Clone)]
pub(crate) enum Definition {
    Unit(DeltaUnit),
    Expr(String),
}

/// The definition of a derived unit, `1 unit = factor × definition`, for
/// [`UnitRegistry::add_derived`](crate::UnitRegistry::add_derived).
#[derive(Debug, Clone)]
pub struct DerivedDef {
    name: Box<str>,
    symbol: Box<str>,
    definition: Definition,
    factor: f64,
    prefix_families: Vec<Box<str>>,
    aliases: Vec<Box<str>>,
}

impl DerivedDef {
    /// A derived unit named `name`/`symbol`, defined as `definition`; factor `1`, not prefixable.
    #[must_use]
    pub fn new(name: &str, symbol: &str, definition: &DeltaUnit) -> Self {
        Self {
            name: name.into(),
            symbol: symbol.into(),
            definition: Definition::Unit(definition.clone()),
            factor: 1.0,
            prefix_families: Vec::new(),
            aliases: Vec::new(),
        }
    }

    /// A derived unit named `name`/`symbol`, defined by the unit expression `expr`
    /// (`"kg*m^2/s^2"`); factor `1`, not prefixable.
    ///
    /// `expr` is parsed when the definition is added, against that registry.
    #[must_use]
    pub fn from_expr(name: &str, symbol: &str, expr: &str) -> Self {
        Self {
            name: name.into(),
            symbol: symbol.into(),
            definition: Definition::Expr(expr.to_string()),
            factor: 1.0,
            prefix_families: Vec::new(),
            aliases: Vec::new(),
        }
    }

    /// The factor in `1 unit = factor × definition` (`1e3` for `km` from `m`). Default: `1.0`.
    #[must_use]
    pub fn factor(self, factor: f64) -> Self {
        Self { factor, ..self }
    }

    /// The prefix families the unit takes, as a union (`kJ` from `J` when the family of
    /// `kilo` is listed). Default: none.
    #[must_use]
    pub fn prefixes(self, families: &[&str]) -> Self {
        let prefix_families = families.iter().map(|&family| family.into()).collect();
        Self {
            prefix_families,
            ..self
        }
    }

    /// Adds `alias`: another identifier for this unit (`litre` for `liter`). It resolves like
    /// the name, takes prefixes when the unit is [`prefixes`](Self::prefixes), and is never
    /// displayed. Repeatable.
    #[must_use]
    pub fn alias(mut self, alias: &str) -> Self {
        self.aliases.push(alias.into());
        self
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn symbol(&self) -> &str {
        &self.symbol
    }

    pub(crate) fn definition(&self) -> &Definition {
        &self.definition
    }

    pub(crate) fn numerical_factor(&self) -> f64 {
        self.factor
    }

    pub(crate) fn prefix_families(&self) -> &[Box<str>] {
        &self.prefix_families
    }

    pub(crate) fn aliases(&self) -> &[Box<str>] {
        &self.aliases
    }
}

/// The definition of a point (affine) unit, for
/// [`UnitRegistry::add_point`](crate::UnitRegistry::add_point): a reading `x` in it is the
/// delta value `x + offset`.
#[derive(Debug, Clone)]
pub struct PointDef {
    name: Box<str>,
    symbol: Box<str>,
    delta: DeltaUnit,
    offset: f64,
    aliases: Vec<Box<str>>,
}

impl PointDef {
    /// A point unit named `name`/`symbol` on the scale of `delta`, with its zero at `offset` in
    /// `delta`'s units (`degC`: `K` and `273.15`).
    #[must_use]
    pub fn new(name: &str, symbol: &str, delta: &DeltaUnit, offset: f64) -> Self {
        Self {
            name: name.into(),
            symbol: symbol.into(),
            delta: delta.clone(),
            offset,
            aliases: Vec::new(),
        }
    }

    /// Adds `alias`: another identifier for this unit (`celsius` for `degree_Celsius`). It
    /// resolves like the name and is never displayed. Repeatable.
    #[must_use]
    pub fn alias(mut self, alias: &str) -> Self {
        self.aliases.push(alias.into());
        self
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn symbol(&self) -> &str {
        &self.symbol
    }

    pub(crate) fn delta(&self) -> &DeltaUnit {
        &self.delta
    }

    pub(crate) fn offset(&self) -> f64 {
        self.offset
    }

    pub(crate) fn aliases(&self) -> &[Box<str>] {
        &self.aliases
    }
}

/// The definition of a scale, for [`UnitRegistry::add_scale`](crate::UnitRegistry::add_scale):
/// a unit and the position of its zero.
#[derive(Debug, Clone)]
pub struct ScaleDef {
    name: Box<str>,
    symbol: Box<str>,
    unit: DeltaUnit,
    anchor: Option<(Scale, f64)>,
    aliases: Vec<Box<str>>,
}

impl ScaleDef {
    /// A root scale named `name`/`symbol`, measured in `unit`, with a zero of its own
    /// (altitude above sea level, in `m`).
    #[must_use]
    pub fn root(name: &str, symbol: &str, unit: &DeltaUnit) -> Self {
        Self {
            name: name.into(),
            symbol: symbol.into(),
            unit: unit.clone(),
            anchor: None,
            aliases: Vec::new(),
        }
    }

    /// A scale named `name`/`symbol`, measured in `unit`, with its zero at the value `zero` on
    /// `reference`, in the reference's unit (height above an airfield in `ft`: the altitude
    /// scale in `m`, and the airfield's altitude, `250`).
    #[must_use]
    pub fn new(name: &str, symbol: &str, unit: &DeltaUnit, reference: &Scale, zero: f64) -> Self {
        Self {
            name: name.into(),
            symbol: symbol.into(),
            unit: unit.clone(),
            anchor: Some((reference.clone(), zero)),
            aliases: Vec::new(),
        }
    }

    /// Adds `alias`: another identifier for this scale (`elevation` for `altitude`). It
    /// resolves like the name and is never displayed. Repeatable.
    #[must_use]
    pub fn alias(mut self, alias: &str) -> Self {
        self.aliases.push(alias.into());
        self
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn symbol(&self) -> &str {
        &self.symbol
    }

    pub(crate) fn unit(&self) -> &DeltaUnit {
        &self.unit
    }

    /// The reference scale and the zero on it; `None` for a root.
    pub(crate) fn anchor(&self) -> Option<(&Scale, f64)> {
        self.anchor.as_ref().map(|anchor| (&anchor.0, anchor.1))
    }

    pub(crate) fn aliases(&self) -> &[Box<str>] {
        &self.aliases
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{UnitRegistryId, test_utils::make_scale_atom};

    #[test]
    fn base_defaults() {
        let dimension = Dimension::dimensionless();
        let def = BaseDef::new("name", "sym", &dimension);
        assert_eq!(def.name(), "name");
        assert_eq!(def.symbol(), "sym");
        assert_eq!(def.dimension(), &dimension);
        assert!(def.prefix_families().is_empty());
        assert!(def.prefix().is_none());
        assert!(def.aliases().is_empty());
    }

    #[test]
    fn derived_defaults() {
        let unit = DeltaUnit::dimensionless();
        let from_unit = DerivedDef::new("name", "sym", &unit);
        let from_expr = DerivedDef::from_expr("name", "sym", "m/s");
        for def in [&from_unit, &from_expr] {
            assert_eq!(def.name(), "name");
            assert_eq!(def.symbol(), "sym");
            assert_eq!(def.numerical_factor(), 1.0);
            assert!(def.prefix_families().is_empty());
            assert!(def.aliases().is_empty());
        }
        assert!(matches!(from_unit.definition(), Definition::Unit(u) if *u == unit));
        assert!(matches!(from_expr.definition(), Definition::Expr(e) if e == "m/s"));
    }

    #[test]
    fn factor_replaces() {
        let def = DerivedDef::new("name", "sym", &DeltaUnit::dimensionless())
            .factor(2.0)
            .factor(3.0);
        assert_eq!(def.numerical_factor(), 3.0);
    }

    #[test]
    fn aliases_accumulate() {
        let def = DerivedDef::new("name", "sym", &DeltaUnit::dimensionless())
            .alias("a")
            .alias("b");
        let expected: [Box<str>; 2] = ["a".into(), "b".into()];
        assert_eq!(def.aliases(), expected);
    }

    #[test]
    fn point_defaults() {
        let delta = DeltaUnit::dimensionless();
        let def = PointDef::new("name", "sym", &delta, 1.5);
        assert_eq!(def.name(), "name");
        assert_eq!(def.symbol(), "sym");
        assert_eq!(def.delta(), &delta);
        assert_eq!(def.offset(), 1.5);
        assert!(def.aliases().is_empty());
    }

    #[test]
    fn scale_root_defaults() {
        let unit = DeltaUnit::dimensionless();
        let def = ScaleDef::root("name", "sym", &unit);
        assert_eq!(def.name(), "name");
        assert_eq!(def.symbol(), "sym");
        assert_eq!(def.unit(), &unit);
        assert!(def.anchor().is_none());
        assert!(def.aliases().is_empty());
    }

    #[test]
    fn scale_defaults() {
        let unit = DeltaUnit::dimensionless();
        let reference_atom = make_scale_atom(UnitRegistryId::next(), "ref", &unit, None);
        let reference = Scale::from_atom(&reference_atom);
        let def = ScaleDef::new("name", "sym", &unit, &reference, 1.5);
        assert_eq!(def.name(), "name");
        assert_eq!(def.symbol(), "sym");
        assert_eq!(def.unit(), &unit);
        assert_eq!(def.anchor(), Some((&reference, 1.5)));
        assert!(def.aliases().is_empty());
    }

    #[test]
    fn scale_aliases_accumulate() {
        let def = ScaleDef::root("name", "sym", &DeltaUnit::dimensionless())
            .alias("a")
            .alias("b");
        let expected: [Box<str>; 2] = ["a".into(), "b".into()];
        assert_eq!(def.aliases(), expected);
    }
}
