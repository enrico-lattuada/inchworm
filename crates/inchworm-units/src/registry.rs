//! [`UnitRegistry`]: the mutable, instance-based namespace that units are registered in,
//! and the only place unit invariants are checked.

mod bases;
mod name_table;
mod prefix_table;
mod prefixed_cache;
mod scale_table;
mod systems;
mod unit_table;

use std::{collections::HashSet, sync::Arc};

use inchworm_dimensions::{Compatibility, DimRegistry, Dimension, DimensionError, Exp};

use crate::{
    BaseDef, DeltaUnit, DerivedDef, PointDef, PointUnit, Scale, ScaleDef, System, Unit, UnitError,
    UnitId, UnitRegistryId,
    atom::{AtomData, AtomKind, Expansion, PointAtom, PointData, UnitAtom},
    def::Definition,
    factor::Factor,
    fold::lookup_key,
    parse::{UnitExpression, parse_definition, parse_unit_expr, validate_ident},
    scale::{ScaleAtom, ScaleData},
};

use bases::{AxisError, Bases};
use name_table::Named;
use prefix_table::{Prefix, PrefixTable};
use prefixed_cache::PrefixedCache;
use scale_table::ScaleTable;
use systems::{Systems, check_units};
use unit_table::{Entry, UnitTable};

#[cfg(feature = "toml")]
use crate::loader::load_registry;

pub(crate) const DEFAULT_REGISTRY_VERSION: &str = "0";

/// A mutable namespace and factory for named units.
///
/// Instance-based: multiple registries coexist. Units from different
/// registries cannot be mixed; the mismatch is detected via the [`UnitRegistryId`]
/// carried by every atom.
///
/// # Identifiers
///
/// Unit, prefix, and scale names, symbols, and aliases are identifiers: any run of characters
/// other than whitespace, control characters, the operators `* · × / ^ - ( )`,
/// superscript digits and signs, and the reserved characters `. , + = [ ] { } ; :`,
/// not starting with an ASCII digit. So `µm`, `Ω`, `°C`, and `fl_oz` are all identifiers.
///
/// Six look-alike code points are folded to one form whenever an identifier is
/// registered or looked up, following Unicode normalization:
///
/// | Typed | Read as |
/// |---|---|
/// | `µ` U+00B5 micro sign | `μ` U+03BC Greek small letter mu |
/// | `Ω` U+2126 ohm sign | `Ω` U+03A9 Greek capital letter omega |
/// | `Å` U+212B angstrom sign | `Å` U+00C5 Latin capital letter A with ring above |
/// | `K` U+212A kelvin sign | `K` U+004B Latin capital letter K |
/// | `℃` U+2103 degree Celsius | `°C` |
/// | `℉` U+2109 degree Fahrenheit | `°F` |
///
/// Either spelling finds the same unit, and two identifiers that differ only by these
/// code points cannot both be registered: the second is a [`UnitError::DuplicateName`].
/// The spelling given at registration is the one [`Display`](std::fmt::Display) prints.
///
/// Units and scales are looked up separately: [`get`](Self::get) and [`parse`](Self::parse)
/// find units, [`scale`](Self::scale) and [`parse_scale`](Self::parse_scale) find scales.
/// An identifier names at most one unit and at most one scale, and it names both only when
/// the scale is measured in that unit.
///
/// ```
/// use inchworm_dimensions::DimRegistry;
/// use inchworm_units::{BaseDef, UnitRegistry};
///
/// let mut dims = DimRegistry::new("lengths");
/// let length = dims.add_base("length").unwrap();
/// let mut units = UnitRegistry::new("si", dims);
/// units.add_prefix("micro", "\u{3BC}", 1e-6, "si").unwrap(); // Greek mu
/// units.add_base(BaseDef::new("meter", "m", &length).prefixes(&["si"])).unwrap();
///
/// // The micro sign finds the same unit as the Greek mu.
/// assert_eq!(units.get("\u{B5}m"), units.get("\u{3BC}m"));
/// ```
///
/// # Examples
///
/// ```
/// use inchworm_dimensions::DimRegistry;
/// use inchworm_units::{BaseDef, DerivedDef, UnitRegistry};
///
/// let mut dims = DimRegistry::new("mechanics");
/// let length = dims.add_base("length").unwrap();
/// let mass = dims.add_base("mass").unwrap();
/// let mut units = UnitRegistry::new("mks", dims);
/// units.add_prefix("kilo", "k", 1e3, "si").unwrap();
///
/// let m = units.add_base(BaseDef::new("meter", "m", &length).prefixes(&["si"])).unwrap();
/// let kg = units.add_base(BaseDef::new("gram", "g", &mass).prefixes(&["si"]).prefixed("kilo")).unwrap();
/// let km = units.add_derived(DerivedDef::new("kilometer", "km", &m).factor(1e3)).unwrap();
///
/// assert_eq!(units.base_units().count(), 2); // kg and m
/// assert!(units.get("g").is_some());         // the stem is registered too
/// assert_eq!(km.to_base().unwrap().1, m);
/// assert_eq!(units.base_unit(&mass), Some(kg));
/// ```
pub struct UnitRegistry {
    id: UnitRegistryId,
    name: Box<str>,
    version: Box<str>,
    dims: Arc<DimRegistry>,
    units: UnitTable,
    bases: Bases,
    prefixes: PrefixTable,
    prefixed: PrefixedCache,
    scales: ScaleTable,
    systems: Systems,
}

// ---- instantiation ----
impl UnitRegistry {
    /// Creates an empty registry named `name`, on the dimensions of `dims`: every dimension
    /// given to it later must come from `dims`.
    ///
    /// `dims` is a [`DimRegistry`], moved in, or an `Arc<DimRegistry>` shared with other
    /// owners; the registry only reads it.
    pub fn new(name: &str, dims: impl Into<Arc<DimRegistry>>) -> Self {
        Self::new_with_meta(name, DEFAULT_REGISTRY_VERSION, dims.into())
    }

    pub(crate) fn new_with_meta(name: &str, version: &str, dims: Arc<DimRegistry>) -> Self {
        Self {
            id: UnitRegistryId::next(),
            name: name.into(),
            version: version.into(),
            dims,
            units: UnitTable::default(),
            bases: Bases::default(),
            prefixes: PrefixTable::default(),
            prefixed: PrefixedCache::default(),
            scales: ScaleTable::default(),
            systems: Systems::default(),
        }
    }

    /// Creates a new [`UnitRegistry`] from the source definitions in TOML format.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::DefinitionFile`] if the source is not valid TOML, does not match the
    /// schema, has an unsupported schema version, or has a scale with only one of `reference`
    /// and `zero`.
    /// Returns [`UnitError::CyclicDefinition`] if definitions refer to each other in a cycle.
    /// Returns [`UnitError::Dimension`] wrapping
    /// [`UnknownDimension`](inchworm_dimensions::DimensionError::UnknownDimension) if a base
    /// unit's dimension is not in `dims`.
    /// Returns [`UnitError::UnknownScale`] if a scale's `reference` names no scale of the file.
    /// Returns any error of [`add_prefix`](Self::add_prefix), [`add_base`](Self::add_base),
    /// [`add_derived`](Self::add_derived), [`add_point`](Self::add_point), or
    /// [`add_scale`](Self::add_scale) for an entry, such as [`UnitError::DuplicateName`] or
    /// [`UnitError::UnknownUnit`]; a point unit's `delta` that is itself a point unit is
    /// [`UnitError::NotComposable`].
    #[cfg(feature = "toml")]
    pub fn from_toml_str(src: &str, dims: impl Into<Arc<DimRegistry>>) -> Result<Self, UnitError> {
        load_registry(src, dims)
    }

    /// Creates a new [`UnitRegistry`] with the source definitions from the TOML file at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::Io`] if the file cannot be read.
    /// Returns [`UnitError::DefinitionFile`] if the file is not UTF-8, is not valid TOML, does
    /// not match the schema, has an unsupported schema version, or has a scale with only one of
    /// `reference` and `zero`.
    /// Returns [`UnitError::CyclicDefinition`] if definitions refer to each other in a cycle.
    /// Returns [`UnitError::Dimension`] wrapping
    /// [`UnknownDimension`](inchworm_dimensions::DimensionError::UnknownDimension) if a base
    /// unit's dimension is not in `dims`.
    /// Returns [`UnitError::UnknownScale`] if a scale's `reference` names no scale of the file.
    /// Returns any error of [`add_prefix`](Self::add_prefix), [`add_base`](Self::add_base),
    /// [`add_derived`](Self::add_derived), [`add_point`](Self::add_point), or
    /// [`add_scale`](Self::add_scale) for an entry, such as [`UnitError::DuplicateName`] or
    /// [`UnitError::UnknownUnit`]; a point unit's `delta` that is itself a point unit is
    /// [`UnitError::NotComposable`].
    #[cfg(feature = "toml")]
    pub fn from_toml_file(
        path: &std::path::Path,
        dims: impl Into<Arc<DimRegistry>>,
    ) -> Result<Self, UnitError> {
        let bytes = std::fs::read(path).map_err(|source| UnitError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let src = String::from_utf8(bytes)
            .map_err(|e| UnitError::DefinitionFile(format!("{}: {e}", path.display())))?;
        load_registry(&src, dims)
    }
}

// ---- accessors ----
impl UnitRegistry {
    /// This registry's process-unique id.
    pub fn id(&self) -> UnitRegistryId {
        self.id
    }

    /// This registry's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// This registry's version.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The dimension registry this registry's units are built on.
    pub fn dims(&self) -> &DimRegistry {
        &self.dims
    }

    /// The dimension registry this registry's units are built on, as the shared handle: clone
    /// it to give another owner the same registry.
    pub fn shared_dims(&self) -> &Arc<DimRegistry> {
        &self.dims
    }

    /// Returns the unit named `name_or_symbol` (`meter` or `m`), or its prefixed form
    /// (`kilometer` or `km`), or `None`. Look-alike code points are folded
    /// (see [`Identifiers`](Self#identifiers)), so `µm` and `μm` find the same unit.
    pub fn get(&self, name_or_symbol: &str) -> Option<Unit> {
        self.resolve_ident(name_or_symbol).ok()
    }

    /// Returns the scale named `name_or_symbol` (its name, symbol, or an alias), or `None`.
    /// Looks among scales only: a unit is never returned, and look-alike code points are
    /// folded as in [`get`](Self::get).
    pub fn scale(&self, name_or_symbol: &str) -> Option<Scale> {
        self.scales.find(name_or_symbol).map(Scale::from_atom)
    }

    /// Returns this registry's base units, one per axis: per irreducible dimension that has a unit.
    pub fn base_units(&self) -> impl Iterator<Item = DeltaUnit> + '_ {
        self.bases.atoms().map(DeltaUnit::from_atom)
    }

    /// Returns the unit of the irreducible `dimension`, or `None` if it has none.
    ///
    /// Usually that is the dimension's base unit: `m` for `length`. A base unit of a compound
    /// dimension adds the axis of its one factor that had no base unit (see
    /// [`add_base`](Self::add_base)); the unit of that axis is the base unit divided by the base
    /// units of its other factors. In a registry built on force rather than mass, with `m`, `s`,
    /// and `N` as base units, the unit of `mass` is `s²·N/m`.
    ///
    /// ```
    /// use inchworm_dimensions::DimRegistry;
    /// use inchworm_units::{BaseDef, UnitRegistry};
    ///
    /// let mut dims = DimRegistry::new("mechanics");
    /// let length = dims.add_base("length").unwrap();
    /// let mass = dims.add_base("mass").unwrap();
    /// let time = dims.add_base("time").unwrap();
    /// let force = dims.add_derived_expr("force", "mass * length / time^2").unwrap();
    ///
    /// let mut ureg = UnitRegistry::new("gravitational", dims);
    /// ureg.add_base(BaseDef::new("meter", "m", &length)).unwrap();
    /// ureg.add_base(BaseDef::new("second", "s", &time)).unwrap();
    /// ureg.add_base(BaseDef::new("newton", "N", &force)).unwrap();
    ///
    /// assert_eq!(ureg.base_unit(&length).unwrap().to_string(), "m");
    /// assert_eq!(ureg.base_unit(&mass).unwrap().to_string(), "s^2*N/m");
    /// ```
    ///
    /// An alias of a dimension (`distance := length`) finds the same base unit.
    pub fn base_unit(&self, dimension: &Dimension) -> Option<DeltaUnit> {
        self.bases.unit_of(dimension)
    }

    fn find_prefix(&self, name: &str) -> Result<&Prefix, UnitError> {
        self.prefixes
            .find(name)
            .ok_or_else(|| UnitError::UnknownPrefix {
                name: name.into(),
                registry: self.name().into(),
            })
    }
}

// ---- insertion (mutation) ----
impl UnitRegistry {
    /// Unchecked: builds and stores the atom. Callers must validate the name,
    /// symbol and every other input first (see the `validate_*` helpers).
    fn insert_base(
        &mut self,
        name: &str,
        symbol: &str,
        dimension: &Dimension,
        axis: Dimension,
        prefix_families: &[Box<str>],
        aliases: &[Box<str>],
    ) -> UnitAtom {
        let data = AtomData {
            id: UnitId::next(),
            registry_id: self.id,
            name: name.into(),
            symbol: symbol.into(),
            dimension: dimension.clone(),
            prefix_families: prefix_families.into(),
            kind: AtomKind::Base,
            aliases: aliases.into(),
        };
        let atom = UnitAtom::new(data);
        self.bases.insert(axis, atom.clone());
        self.units.insert(Entry::Delta(atom.clone()));
        atom
    }

    /// Unchecked: builds and stores the atom. Callers must validate the name,
    /// symbol and every other input first (see the `validate_*` helpers).
    fn insert_derived(
        &mut self,
        name: &str,
        symbol: &str,
        expansion: Expansion,
        prefix_families: &[Box<str>],
        aliases: &[Box<str>],
    ) -> UnitAtom {
        let data = AtomData {
            id: UnitId::next(),
            registry_id: self.id,
            name: name.into(),
            symbol: symbol.into(),
            dimension: expansion.base().dimension().clone(),
            prefix_families: prefix_families.into(),
            kind: AtomKind::Derived(Box::new(expansion)),
            aliases: aliases.into(),
        };
        let atom = UnitAtom::new(data);
        self.units.insert(Entry::Delta(atom.clone()));
        atom
    }

    /// Unchecked: builds and stores the atom. Callers must validate the name,
    /// symbol and every other input first (see the `validate_*` helpers).
    fn insert_point(
        &mut self,
        name: &str,
        symbol: &str,
        delta: &DeltaUnit,
        offset: f64,
        aliases: &[Box<str>],
    ) -> PointUnit {
        let data = PointData {
            id: UnitId::next(),
            registry_id: self.id,
            name: name.into(),
            symbol: symbol.into(),
            delta: delta.clone(),
            offset,
            aliases: aliases.into(),
        };
        let atom = PointAtom::new(data);
        let unit = PointUnit::from_atom(&atom);
        self.units.insert(Entry::Point(atom));
        unit
    }

    /// Unchecked: stores the scale. Callers must validate its definition first (see the
    /// `validate_*` helpers).
    fn insert_scale(&mut self, data: ScaleData) -> Scale {
        let atom = ScaleAtom::new(data);
        let scale = Scale::from_atom(&atom);
        self.scales.insert(atom);
        scale
    }
}

// ---- validation ----
impl UnitRegistry {
    fn validate_unit(
        &self,
        name: &str,
        symbol: &str,
        aliases: &[Box<str>],
    ) -> Result<(), UnitError> {
        validate_ident(name)?;
        validate_ident(symbol)?;
        for alias in aliases {
            validate_ident(alias)?;
        }

        if self.units.is_taken(name) || self.prefixes.is_name(name) || self.scales.is_taken(name) {
            return Err(self.duplicate(name));
        }
        if self.units.is_taken(symbol) || self.scales.is_taken(symbol) {
            return Err(self.duplicate(symbol));
        }
        for alias in aliases {
            if self.units.is_taken(alias)
                || self.prefixes.is_name(alias)
                || self.scales.is_taken(alias)
            {
                return Err(self.duplicate(alias));
            }
        }

        self.validate_distinct_identifiers(name, symbol, aliases)
    }

    /// Checks the identifiers of a new scale measured in `unit`: valid, free among scales,
    /// distinct, and naming no unit other than `unit`.
    fn validate_scale(
        &self,
        name: &str,
        symbol: &str,
        aliases: &[Box<str>],
        unit: &DeltaUnit,
    ) -> Result<(), UnitError> {
        validate_ident(name)?;
        validate_ident(symbol)?;
        for alias in aliases {
            validate_ident(alias)?;
        }

        if self.scales.is_taken(name) {
            return Err(self.duplicate(name));
        }
        if self.scales.is_taken(symbol) {
            return Err(self.duplicate(symbol));
        }
        for alias in aliases {
            if self.scales.is_taken(alias) {
                return Err(self.duplicate(alias));
            }
        }

        self.validate_distinct_identifiers(name, symbol, aliases)?;

        let idents = [name, symbol]
            .into_iter()
            .chain(aliases.iter().map(AsRef::as_ref));
        for ident in idents {
            let names_another_unit = self
                .get(ident)
                .is_some_and(|found| !matches!(&found, Unit::Delta(delta) if delta == unit));
            if names_another_unit {
                return Err(self.duplicate(ident));
            }
        }
        Ok(())
    }

    /// Checks that `reference` belongs to this registry and that `unit` measures the same kind
    /// of quantity as the reference's unit.
    fn validate_reference(&self, unit: &DeltaUnit, reference: &Scale) -> Result<(), UnitError> {
        if reference.registry_id() != self.id() {
            return Err(UnitError::CrossRegistry {
                left: self.id(),
                right: reference.registry_id(),
            });
        }
        let (left, right) = (unit.dimension(), reference.dimension());
        match left.compatibility(right) {
            Compatibility::Full => Ok(()),
            Compatibility::Partial => Err(UnitError::PartiallyCompatibleDimensions {
                left: left.clone(),
                right: right.clone(),
            }),
            Compatibility::Incompatible => Err(UnitError::IncompatibleDimensions {
                left: left.clone(),
                right: right.clone(),
            }),
        }
    }

    /// Checks that the zero of the scale `name` is finite.
    fn validate_zero(&self, name: &str, zero: f64) -> Result<(), UnitError> {
        if !zero.is_finite() {
            return Err(UnitError::NonFiniteZero {
                name: name.into(),
                registry: self.name().into(),
                zero,
            });
        }
        Ok(())
    }

    /// The [`UnitError::DuplicateName`] for `taken` in this registry.
    fn duplicate(&self, taken: &str) -> UnitError {
        UnitError::DuplicateName {
            name: taken.into(),
            registry: self.name().into(),
        }
    }

    /// Checks that no alias repeats the name, the symbol, or another alias, look-alikes folded.
    fn validate_distinct_identifiers(
        &self,
        name: &str,
        symbol: &str,
        aliases: &[Box<str>],
    ) -> Result<(), UnitError> {
        let mut seen = HashSet::from([lookup_key(name), lookup_key(symbol)]);
        for alias in aliases {
            if !seen.insert(lookup_key(alias)) {
                return Err(self.duplicate(alias));
            }
        }
        Ok(())
    }

    fn validate_registry(&self, unit: &DeltaUnit) -> Result<(), UnitError> {
        if let Some(registry_id) = unit.registry_id()
            && registry_id != self.id()
        {
            return Err(UnitError::CrossRegistry {
                left: self.id(),
                right: registry_id,
            });
        }
        Ok(())
    }

    fn validate_base_dimension(
        &self,
        name: &str,
        dimension: &Dimension,
    ) -> Result<Dimension, UnitError> {
        if let Some(registry_id) = dimension.registry_id()
            && registry_id != self.dims().id()
        {
            return Err(UnitError::Dimension(DimensionError::CrossRegistry {
                left: self.dims().id(),
                right: registry_id,
            }));
        }
        self.bases.axis_for(dimension).map_err(|err| match err {
            AxisError::Taken(existing) => UnitError::DuplicateBase {
                name: name.into(),
                existing: existing.name.to_string(),
                registry: self.name().into(),
            },
            AxisError::Invalid => UnitError::InvalidBaseDimension {
                name: name.into(),
                registry: self.name().into(),
            },
        })
    }

    fn validate_factor(&self, name: &str, factor: f64) -> Result<Factor, UnitError> {
        Factor::new(factor).ok_or_else(|| UnitError::InvalidFactor {
            name: name.into(),
            registry: self.name().into(),
            factor,
        })
    }

    fn validate_offset(&self, name: &str, offset: f64) -> Result<(), UnitError> {
        if !offset.is_finite() {
            return Err(UnitError::NonFiniteOffset {
                name: name.into(),
                registry: self.name().into(),
                offset,
            });
        }
        Ok(())
    }

    fn validate_prefix(&self, name: &str, symbol: &str) -> Result<(), UnitError> {
        validate_ident(name)?;
        validate_ident(symbol)?;
        if self.prefixes.is_taken(name) || self.units.is_taken(name) {
            Err(UnitError::DuplicateName {
                name: name.into(),
                registry: self.name().into(),
            })
        } else if self.prefixes.is_taken(symbol) {
            Err(UnitError::DuplicateName {
                name: symbol.into(),
                registry: self.name().into(),
            })
        } else {
            Ok(())
        }
    }

    /// Checks that every family in `families` has at least one registered prefix, so a
    /// misspelt family is caught when the unit is added.
    fn validate_prefix_families(&self, families: &[Box<str>]) -> Result<(), UnitError> {
        match families
            .iter()
            .find(|family| !self.prefixes.has_family(family))
        {
            Some(family) => Err(UnitError::UnknownPrefixFamily {
                family: family.to_string(),
                registry: self.name().into(),
            }),
            None => Ok(()),
        }
    }
}

// ---- definition (mutation) ----
impl UnitRegistry {
    /// Adds a base unit: a reference unit of the registry, which other units are measured in.
    ///
    /// Usually the dimension is irreducible and has no base unit yet: `meter` for `length`,
    /// `radian` for `plane_angle`. It may also be compound, if every factor but one already has
    /// a base unit and that one appears at power 1 or -1. The new unit then is the reference for
    /// that factor. In a registry with base units `m` and `s`, a base unit `newton` of `force`
    /// (`mass·length/time²`) is the reference for mass, whose unit becomes `s²·N/m` (see
    /// [`base_unit`](Self::base_unit)). Such a unit is defined relative to the base units of its
    /// other factors: on `ft` instead of `m`, the same definition would give a different unit.
    /// That is why `meter` cannot be [removed](Self::remove) while `newton` relies on it.
    ///
    /// With [`BaseDef::prefixed`], the prefixed form (`kilogram`/`kg`) becomes the base and the
    /// named unit (`gram`/`g`) is registered as its stem; the stem must list the family of that
    /// prefix in [`BaseDef::prefixes`].
    ///
    /// Prefixes must be added before the units that take their families.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::InvalidName`] if the name, symbol, or an alias, or for a prefixed
    /// base their prefixed name or symbol, is not an identifier.
    /// Returns [`UnitError::DuplicateName`] if the name, symbol, an alias, or the prefixed name
    /// or symbol is already a unit or scale name, symbol, or alias; if the name or an alias is a
    /// prefix name; if an alias repeats the name, symbol, or another alias; or if an alias of a
    /// prefixed base's stem is the base's name or symbol.
    /// Returns [`UnitError::UnknownPrefix`] if a prefixed base's prefix is not in the registry.
    /// Returns [`UnitError::UnknownPrefixFamily`] if a family in [`BaseDef::prefixes`] has no
    /// registered prefix.
    /// Returns [`UnitError::PrefixNotAccepted`] if a prefixed base's prefix belongs to a family
    /// the unit does not take.
    /// Returns [`UnitError::NumericalFactorOutOfRange`] if a prefixed base's stem numerical factor
    /// (the reciprocal of the prefix factor) overflows or underflows.
    /// Returns [`UnitError::Dimension`] wrapping
    /// [`DimensionError::CrossRegistry`] if the dimension comes from another dimension registry.
    /// Returns [`UnitError::InvalidBaseDimension`] if the dimension does not add exactly one
    /// irreducible dimension without a base unit, at power 1 or -1.
    /// Returns [`UnitError::DuplicateBase`] if the dimension is irreducible and already has a base
    /// unit.
    pub fn add_base(&mut self, def: BaseDef) -> Result<DeltaUnit, UnitError> {
        match def.prefix() {
            None => {
                self.validate_unit(def.name(), def.symbol(), def.aliases())?;
                self.validate_prefix_families(def.prefix_families())?;
                let axis = self.validate_base_dimension(def.name(), def.dimension())?;
                let atom = self.insert_base(
                    def.name(),
                    def.symbol(),
                    def.dimension(),
                    axis,
                    def.prefix_families(),
                    def.aliases(),
                );
                let unit = DeltaUnit::from_atom(&atom);
                Ok(unit)
            }
            Some(prefix) => self.add_prefixed_base(prefix, &def),
        }
    }

    /// The prefixed path of [`add_base`](Self::add_base): registers `prefix` + the stem as the
    /// base and the stem as a derived unit. Validates everything before inserting, so an error
    /// leaves the registry unchanged.
    fn add_prefixed_base(&mut self, prefix: &str, def: &BaseDef) -> Result<DeltaUnit, UnitError> {
        let prefix = self.find_prefix(prefix)?.clone();
        let (stem_name, stem_symbol) = (def.name(), def.symbol());
        let dimension = def.dimension();
        let name = format!("{}{stem_name}", prefix.name);
        let symbol = format!("{}{stem_symbol}", prefix.symbol);
        // Validate everything first, so an error leaves the registry unchanged.
        self.validate_unit(&name, &symbol, &[])?;
        self.validate_unit(stem_name, stem_symbol, def.aliases())?;
        self.validate_prefix_families(def.prefix_families())?;
        if !def.prefix_families().contains(&prefix.family) {
            return Err(UnitError::PrefixNotAccepted {
                prefix: prefix.name.into(),
                family: prefix.family.into(),
                unit: stem_name.into(),
                registry: self.name().into(),
            });
        }
        let base_keys = [lookup_key(&name), lookup_key(&symbol)];
        if let Some(alias) = def
            .aliases()
            .iter()
            .find(|alias| base_keys.contains(&lookup_key(alias)))
        {
            return Err(UnitError::DuplicateName {
                name: alias.to_string(),
                registry: self.name().into(),
            });
        }
        let axis = self.validate_base_dimension(&name, dimension)?;
        let stem_factor = prefix.factor.checked_pow(Exp::int(-1)).ok_or_else(|| {
            UnitError::NumericalFactorOutOfRange {
                unit: stem_name.to_string(),
            }
        })?;

        let atom = self.insert_base(&name, &symbol, dimension, axis, &[], &[]);
        let base = DeltaUnit::from_atom(&atom);
        let expansion = Expansion::new(stem_name, &base, stem_factor)
            .expect("a base atom expands to itself, the reciprocal was validated above");
        let stem = self.insert_derived(
            stem_name,
            stem_symbol,
            expansion,
            def.prefix_families(),
            def.aliases(),
        );
        self.prefixed.insert(stem.id, &prefix.name, atom.clone());
        Ok(base)
    }

    /// Adds a derived (delta) unit: `1 unit = factor × definition`
    /// (`km := 1e3 × m`, `J := 1 × kg·m²/s²`). Its dimension is the definition's.
    ///
    /// A definition built with [`DerivedDef::from_expr`] is parsed here, against this registry;
    /// its numbers are numerical factors (`3600 s`, `1/12 ft`), multiplied into the factor.
    ///
    /// Prefixes must be added before the units that take their families.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::InvalidName`] if the name, symbol, or an alias is not an identifier.
    /// Returns [`UnitError::DuplicateName`] if the name, symbol, or an alias is already a unit
    /// or scale name, symbol, or alias; if the name or an alias is a prefix name; or if an alias
    /// repeats the name, symbol, or another alias.
    /// Returns [`UnitError::Parse`] if the definition's expression cannot be parsed.
    /// Returns [`UnitError::UnknownUnit`] if the expression names a unit unknown to the registry.
    /// Returns [`UnitError::NotPrefixable`] if the expression puts a prefix on a unit that takes
    /// none.
    /// Returns [`UnitError::PrefixNotAccepted`] if the expression puts a prefix on a unit that
    /// does not take its family (`mB` when bytes take no submultiples).
    /// Returns [`UnitError::UnknownPrefixFamily`] if a family in [`DerivedDef::prefixes`] has no
    /// registered prefix.
    /// Returns [`UnitError::NotComposable`] if the expression is or contains a point unit.
    /// Returns [`UnitError::CrossRegistry`] if the definition comes from another unit registry.
    /// Returns [`UnitError::InvalidFactor`] if the factor, times the expression's numerical factor,
    /// is not positive, finite, and normal (`0 m`, `1e400 m`).
    /// Returns [`UnitError::NumericalFactorOutOfRange`] if the definition's numerical factor, or
    /// its product with the factor, overflows or underflows.
    /// Returns [`UnitError::Dimension`] wrapping
    /// [`ExponentOverflow`](inchworm_dimensions::DimensionError::ExponentOverflow)
    /// if expanding the definition to base units overflows an exponent.
    pub fn add_derived(&mut self, def: DerivedDef) -> Result<DeltaUnit, UnitError> {
        self.validate_unit(def.name(), def.symbol(), def.aliases())?;
        self.validate_prefix_families(def.prefix_families())?;
        let (factor, delta) = match def.definition() {
            Definition::Unit(u) => (1.0, u.clone()),
            Definition::Expr(expr) => match self.parse_definition(expr)?.into_parts() {
                (factor, Unit::Delta(d)) => (factor, d),
                (_, Unit::Point(p)) => {
                    return Err(UnitError::NotComposable {
                        name: p.name().into(),
                    });
                }
            },
        };
        self.validate_registry(&delta)?;
        let numerical_factor = self.validate_factor(def.name(), factor * def.numerical_factor())?;
        let expansion = Expansion::new(def.name(), &delta, numerical_factor)?;
        let atom = self.insert_derived(
            def.name(),
            def.symbol(),
            expansion,
            def.prefix_families(),
            def.aliases(),
        );
        let derived = DeltaUnit::from_atom(&atom);
        Ok(derived)
    }

    /// Adds a point (affine) unit: a reading `x` in it is the delta value `x + offset`
    /// (`degC` is `K` with offset 273.15).
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::InvalidName`] if the name, symbol, or an alias is not an identifier.
    /// Returns [`UnitError::DuplicateName`] if the name, symbol, or an alias is already a unit
    /// or scale name, symbol, or alias; if the name or an alias is a prefix name; or if an alias
    /// repeats the name, symbol, or another alias.
    /// Returns [`UnitError::CrossRegistry`] if the delta unit comes from another unit registry.
    /// Returns [`UnitError::NonFiniteOffset`] if the offset is not finite.
    pub fn add_point(&mut self, def: PointDef) -> Result<PointUnit, UnitError> {
        self.validate_unit(def.name(), def.symbol(), def.aliases())?;
        self.validate_registry(def.delta())?;
        self.validate_offset(def.name(), def.offset())?;
        let point = self.insert_point(
            def.name(),
            def.symbol(),
            def.delta(),
            def.offset(),
            def.aliases(),
        );
        Ok(point)
    }

    /// Adds a scale: a unit and the position of its zero. A root scale ([`ScaleDef::root`]) has
    /// a zero of its own; any other ([`ScaleDef::new`]) places its zero on a reference scale.
    ///
    /// The scale's name, symbol, and aliases may be those of the unit it is measured in, and of
    /// no other unit. This is checked when the scale is added: a unit or prefix added later can
    /// still make one of them read as a prefixed unit (a scale `kft`, then a prefix `k` on
    /// `ft`). [`get`](Self::get) then finds that unit, and [`scale`](Self::scale) still finds
    /// the scale.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::InvalidName`] if the name, symbol, or an alias is not an identifier.
    /// Returns [`UnitError::DuplicateName`] if the name, symbol, or an alias is already a scale
    /// name, symbol, or alias, or names a unit other than the scale's own; or if an alias
    /// repeats the name, symbol, or another alias.
    /// Returns [`UnitError::CrossRegistry`] if the unit or the reference comes from another unit
    /// registry.
    /// Returns [`UnitError::IncompatibleDimensions`] if the unit and the reference's unit have
    /// different base signatures (`s` on a scale of `m`).
    /// Returns [`UnitError::PartiallyCompatibleDimensions`] if they share a base signature but
    /// are different kinds.
    /// Returns [`UnitError::NonFiniteZero`] if the zero is not finite.
    /// Returns [`UnitError::NumericalFactorOutOfRange`] if the numerical factor of the unit or of
    /// the reference's unit, relative to the base units, overflows or underflows.
    /// Returns [`UnitError::ConversionOutOfRange`] if the zero, expressed in the scale's unit,
    /// is not representable.
    pub fn add_scale(&mut self, def: ScaleDef) -> Result<Scale, UnitError> {
        self.validate_scale(def.name(), def.symbol(), def.aliases(), def.unit())?;
        self.validate_registry(def.unit())?;
        if let Some((reference, zero)) = def.anchor() {
            self.validate_reference(def.unit(), reference)?;
            self.validate_zero(def.name(), zero)?;
        }
        let data = ScaleData::new(self.id, &def)?;
        Ok(self.insert_scale(data))
    }

    /// Adds a prefix such as `kilo`/`k` with factor `1e3`.
    ///
    /// A prefix symbol may equal a unit symbol (`m` is both milli and meter).
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::InvalidName`] if `name`, `symbol`, or `family` is not an identifier.
    /// Returns [`UnitError::DuplicateName`] if `name` is already a prefix name or symbol or a
    /// unit name, symbol, or alias, or `symbol` is already a prefix name or symbol.
    /// Returns [`UnitError::InvalidFactor`] if `factor` is not positive, finite, and normal.
    pub fn add_prefix(
        &mut self,
        name: &str,
        symbol: &str,
        factor: f64,
        family: &str,
    ) -> Result<(), UnitError> {
        self.validate_prefix(name, symbol)?;
        let factor = self.validate_factor(name, factor)?;
        validate_ident(family)?;
        self.prefixes.insert(Prefix {
            name: name.into(),
            symbol: symbol.into(),
            factor,
            family: family.into(),
        });
        Ok(())
    }

    /// The names of what is registered and depends on `atom`, sorted: units that expand to it,
    /// point units measured on it, base units of compound dimensions whose other factors
    /// include the axis `atom` is the base unit of, scales measured in it, and systems that use
    /// it. A scale is listed as `scale <name>` and a system as `system <name>`.
    fn dependents(&self, atom: &UnitAtom) -> Vec<String> {
        let axis = self.bases.axis_of(atom);
        let mut names: Vec<String> = self
            .units
            .entries()
            .filter(|entry| {
                entry.depends_on(atom)
                    || axis.is_some_and(|axis| entry.is_compound_base_over(axis, atom))
            })
            .map(|entry| entry.name().to_string())
            .collect();
        names.extend(
            self.systems
                .iter()
                .filter(|system| {
                    system
                        .units()
                        .iter()
                        .chain(system.preferred_units())
                        .any(|unit| refers_to(unit, atom))
                })
                .map(|system| format!("system {}", system.name())),
        );
        names.extend(
            self.scales
                .entries()
                .filter(|scale| refers_to(&scale.unit, atom))
                .map(scale_label),
        );
        names.sort_unstable();
        names
    }

    /// Removes the unit registered as `ident` (its name, symbol, or an alias), together with its
    /// symbol and aliases, and returns it. Returns `Ok(None)` if no unit is registered as
    /// `ident`; a prefixed form (`km`) is not a registered unit.
    ///
    /// Unit values obtained earlier keep working. A unit added later under the same name is a
    /// different unit: it compares unequal to the old one, and conversions between them fail.
    ///
    /// Unlike [`DimRegistry::remove`](inchworm_dimensions::DimRegistry::remove), an alias
    /// names the whole unit: aliases are part of the unit's definition.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::RemovalBlocked`] if registered units, scales, or systems depend on
    /// it: derived units that expand to it, point units measured on it, base units of compound
    /// dimensions that rely on it, scales measured in it, or systems that use it. `dependents`
    /// lists their names, sorted, a scale as `scale <name>` and a system as `system <name>`.
    pub fn remove(&mut self, ident: &str) -> Result<Option<Unit>, UnitError> {
        let Some(entry) = self.units.find(ident) else {
            return Ok(None);
        };
        if let Entry::Delta(atom) = entry {
            let dependents = self.dependents(atom);
            if !dependents.is_empty() {
                return Err(UnitError::RemovalBlocked {
                    name: entry.name().to_string(),
                    dependents,
                });
            }
        }
        let entry = self.units.remove(ident).expect("found above");
        if let Entry::Delta(atom) = &entry {
            if matches!(atom.kind, AtomKind::Base) {
                self.bases.remove(atom);
            }
            self.prefixed.remove_stem(atom.id);
        }
        Ok(Some(entry.to_unit()))
    }

    /// The scales placed on `scale`, directly or through other scales, each as `scale <name>`,
    /// sorted.
    fn scale_dependents(&self, scale: &ScaleAtom) -> Vec<String> {
        let mut labels: Vec<String> = self
            .scales
            .entries()
            .filter(|other| other.is_placed_on(scale))
            .map(scale_label)
            .collect();
        labels.sort_unstable();
        labels
    }

    /// Removes the scale registered as `ident` (its name, symbol, or an alias), together with
    /// its symbol and aliases, and returns it. Returns `Ok(None)` if no scale is registered as
    /// `ident`; a unit registered as `ident` stays.
    ///
    /// Scale values obtained earlier keep working, and still convert to the scales they are
    /// related to. A scale added later under the same name is a different scale: it compares
    /// unequal to the old one, and it is related to the old one only if it is placed on the
    /// same root.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::RemovalBlocked`] if registered scales are placed on it, directly or
    /// through other scales. `dependents` lists them as `scale <name>`, sorted.
    pub fn remove_scale(&mut self, ident: &str) -> Result<Option<Scale>, UnitError> {
        let Some(atom) = self.scales.find(ident) else {
            return Ok(None);
        };
        let dependents = self.scale_dependents(atom);
        if !dependents.is_empty() {
            return Err(UnitError::RemovalBlocked {
                name: atom.name().to_string(),
                dependents,
            });
        }
        let atom = self.scales.remove(ident).expect("found above");
        Ok(Some(Scale::from_atom(&atom)))
    }
}

// ---- systems ----
impl UnitRegistry {
    /// Adds `system`, which [`system`](Self::system) then finds by its name.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::InvalidName`] if the system's name is not an identifier.
    /// Returns [`UnitError::DuplicateName`] if a system with that name exists.
    /// Returns [`UnitError::CrossRegistry`] if one of its units comes from another registry.
    /// Returns [`UnitError::InvalidSystemUnit`] if one of its units has a dimension that is not
    /// irreducible (`m/s`).
    /// Returns [`UnitError::DuplicateSystemUnit`] if two of its units share an axis, or two of
    /// its preferred units a dimension.
    pub fn add_system(&mut self, system: System) -> Result<(), UnitError> {
        validate_ident(system.name())?;
        if self.systems.get(system.name()).is_some() {
            return Err(UnitError::DuplicateName {
                name: system.name().into(),
                registry: self.name().into(),
            });
        }
        for unit in system.units().iter().chain(system.preferred_units()) {
            self.validate_registry(unit)?;
        }
        check_units(&system)?;
        self.systems.insert(system);
        Ok(())
    }

    /// The system added under `name`, or `None`.
    pub fn system(&self, name: &str) -> Option<&System> {
        self.systems.get(name)
    }

    /// The default system, or `None` if none was set with
    /// [`set_default_system`](Self::set_default_system).
    pub fn default_system(&self) -> Option<&System> {
        self.systems.default_system()
    }

    /// Makes the system named `name` the default.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::UnknownSystem`] if no system is named `name`; the default is then
    /// unchanged.
    pub fn set_default_system(&mut self, name: &str) -> Result<(), UnitError> {
        if !self.systems.set_default(name) {
            Err(UnitError::UnknownSystem {
                name: name.into(),
                registry: self.name().into(),
            })
        } else {
            Ok(())
        }
    }
}

// ---- prefix cache ----
impl UnitRegistry {
    /// The atom for `prefix` on `stem` (`km`: `k` on `m`), built and interned on first use.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::NumericalFactorOutOfRange`] if the prefix's factor times the stem's
    /// numerical factor leaves the range of a factor.
    fn prefixed_atom(&self, prefix: &Prefix, stem: &UnitAtom) -> Result<UnitAtom, UnitError> {
        self.prefixed
            .get_or_try_insert_with(stem.id, &prefix.name, || {
                let atom_name = format!("{}{}", prefix.name, stem.name);
                let expansion =
                    Expansion::new(&atom_name, &DeltaUnit::from_atom(stem), prefix.factor)?;
                let data = AtomData {
                    id: UnitId::next(),
                    registry_id: self.id,
                    name: atom_name.into(),
                    symbol: format!("{}{}", prefix.symbol, stem.symbol).into(),
                    dimension: stem.dimension.clone(),
                    prefix_families: Box::default(),
                    kind: AtomKind::Derived(Box::new(expansion)),
                    aliases: Box::default(),
                };
                Ok(UnitAtom::new(data))
            })
    }
}

// ---- parsing and loading ----
impl UnitRegistry {
    /// Parses a unit expression (e.g., "m / s^2") against this registry's names.
    ///
    /// Identifiers are matched as in [`Self::get`], look-alikes folded.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::UnknownUnit`] if `expr` contains a unit unknown to the registry.
    /// Returns [`UnitError::Parse`] if `expr` cannot be correctly parsed.
    /// Returns [`UnitError::NotPrefixable`] if the expression puts a prefix on a unit that takes
    /// none.
    /// Returns [`UnitError::PrefixNotAccepted`] if the expression puts a prefix on a unit that
    /// does not take its family (`mB` when bytes take no submultiples).
    /// Returns [`UnitError::NumericalFactorOutOfRange`] if `expr`'s numerical factor overflows or
    /// underflows.
    /// Returns [`UnitError::ScaleInUnitExpression`] if `expr` contains the name of a scale.
    pub fn parse(&self, expr: &str) -> Result<Unit, UnitError> {
        parse_unit_expr(expr, &|name| self.resolve_ident(name))
    }

    /// Returns the scale registered as `name` (its name, symbol, or an alias), or the reason
    /// there is none. Surrounding whitespace is ignored.
    ///
    /// Identifiers are matched as in [`Self::scale`], look-alikes folded.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::NotAScale`] if `name` is a unit or a unit expression (`m`, `km`,
    /// `m/s`).
    /// Returns [`UnitError::UnknownScale`] for any other text.
    pub fn parse_scale(&self, name: &str) -> Result<Scale, UnitError> {
        let name = name.trim();
        if let Some(scale) = self.scale(name) {
            Ok(scale)
        } else if self.parse(name).is_ok() {
            Err(UnitError::NotAScale {
                name: name.into(),
                registry: self.name().into(),
            })
        } else {
            Err(UnitError::UnknownScale {
                name: name.into(),
                registry: self.name().into(),
            })
        }
    }

    /// Parses a definition expression, numeric factors allowed (`3600 s`).
    pub(crate) fn parse_definition(&self, expr: &str) -> Result<UnitExpression, UnitError> {
        parse_definition(expr, &|name| self.resolve_ident(name))
    }

    /// Resolves one identifier as a unit: an exact name or symbol first, then a prefix
    /// followed by a stem that takes the prefix's family (`km` = `k` + `m`), longest prefix first.
    /// An identifier that is no unit but names a scale is a
    /// [`UnitError::ScaleInUnitExpression`].
    fn resolve_ident(&self, ident: &str) -> Result<Unit, UnitError> {
        if let Some(entry) = self.units.find(ident) {
            return Ok(entry.to_unit());
        }
        let mut refusal = None;
        for (split, _) in ident.char_indices().rev().filter(|&(split, _)| split > 0) {
            let (prefix, stem) = ident.split_at(split);
            let Ok(prefix) = self.find_prefix(prefix) else {
                continue;
            };
            match self.units.find(stem) {
                Some(Entry::Delta(stem)) if stem.prefix_families.contains(&prefix.family) => {
                    let atom = self.prefixed_atom(prefix, stem)?;
                    return Ok(Unit::Delta(DeltaUnit::from_atom(&atom)));
                }
                Some(Entry::Delta(stem)) if !stem.prefix_families.is_empty() => {
                    refusal.get_or_insert_with(|| UnitError::PrefixNotAccepted {
                        prefix: prefix.name.clone().into(),
                        family: prefix.family.clone().into(),
                        unit: stem.name.clone().into(),
                        registry: self.name().into(),
                    });
                }
                Some(entry) => {
                    refusal.get_or_insert_with(|| UnitError::NotPrefixable {
                        name: entry.name().into(),
                        registry: self.name().into(),
                    });
                }
                None => {}
            }
        }
        // Checked after the prefix loop, so that a prefixed unit is found before a scale of the
        // same name, and before the refusal, because an exact scale name says more than a prefix
        // split that failed.
        if self.scales.is_taken(ident) {
            return Err(UnitError::ScaleInUnitExpression {
                name: ident.into(),
                registry: self.name().into(),
            });
        }
        Err(refusal.unwrap_or_else(|| UnitError::UnknownUnit {
            name: ident.into(),
            registry: self.name().into(),
        }))
    }
}

// ---- removal dependencies ----
impl Entry {
    /// Returns whether this entry's unit relies on `atom`, other than being it: a unit that
    /// expands to it, or a point unit measured on it.
    fn depends_on(&self, atom: &UnitAtom) -> bool {
        match self {
            Self::Delta(own) => own != atom && refers_to(&DeltaUnit::from_atom(own), atom),
            Self::Point(point) => refers_to(&point.delta, atom),
        }
    }

    /// Whether this entry is a base unit, other than `atom`, whose dimension has `axis` as a
    /// factor: a base unit of a compound dimension relies on the base unit of each of its other
    /// factors.
    fn is_compound_base_over(&self, axis: &Dimension, atom: &UnitAtom) -> bool {
        match self {
            Self::Delta(own) => {
                own != atom
                    && matches!(own.kind, AtomKind::Base)
                    && own
                        .dimension
                        .irreducible_factors()
                        .iter()
                        .any(|(factor, _)| factor == axis)
            }
            Self::Point(_) => false,
        }
    }
}

/// How a scale is listed among dependents: `scale <name>`. Labelled because a scale may share
/// its name with its unit.
fn scale_label(scale: &ScaleAtom) -> String {
    format!("scale {}", scale.name)
}

/// Whether `unit` has `atom` as a factor.
fn has_factor(unit: &DeltaUnit, atom: &UnitAtom) -> bool {
    unit.factors().entries().iter().any(|(a, _)| a == atom)
}

/// Whether `unit` has `atom` as a factor, or a factor that expands to it.
fn refers_to(unit: &DeltaUnit, atom: &UnitAtom) -> bool {
    unit.factors().entries().iter().any(|(factor, _)| {
        factor == atom
            || match &factor.kind {
                AtomKind::Derived(e) => has_factor(e.base(), atom),
                AtomKind::Base => false,
            }
    })
}

#[cfg(test)]
mod tests;
