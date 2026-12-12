//! [`UnitRegistry`]: the mutable, instance-based namespace that units are registered in,
//! and the only place unit invariants are checked.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard},
};

use inchworm_dimensions::{DimRegistry, Dimension, DimensionError, Exp};

use crate::{
    BaseDef, DeltaUnit, DerivedDef, PointDef, PointUnit, System, Unit, UnitError, UnitId,
    UnitRegistryId,
    atom::{AtomData, AtomKind, Expansion, PointAtom, PointData, UnitAtom},
    def::Definition,
    fold::lookup_key,
    parse::{UnitExpression, parse_definition, parse_unit_expr, validate_ident},
    prefix::Prefix,
    scale::Scale,
};

#[cfg(feature = "toml")]
use crate::loader::load_registry;

pub(crate) const DEFAULT_REGISTRY_VERSION: &str = "0";

/// What a registered name refers to.
enum Entry {
    Delta(UnitAtom),
    Point(PointAtom),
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

impl Entry {
    /// The registered name of this entry's unit.
    fn name(&self) -> &str {
        match self {
            Entry::Delta(atom) => &atom.name,
            Entry::Point(atom) => &atom.name,
        }
    }

    /// The registered symbol of this entry's unit.
    fn symbol(&self) -> &str {
        match self {
            Self::Delta(atom) => &atom.symbol,
            Self::Point(atom) => &atom.symbol,
        }
    }

    /// The aliases of this entry's unit.
    fn aliases(&self) -> &[Box<str>] {
        match self {
            Self::Delta(atom) => &atom.aliases,
            Self::Point(atom) => &atom.aliases,
        }
    }

    /// The unit value this entry refers to.
    fn to_unit(&self) -> Unit {
        match self {
            Entry::Delta(atom) => Unit::Delta(DeltaUnit::from_atom(atom)),
            Entry::Point(atom) => Unit::Point(PointUnit::from_atom(atom)),
        }
    }
}

impl Entry {
    fn depends_on(&self, atom: &UnitAtom) -> bool {
        match self {
            Entry::Delta(own) => own != atom && refers_to(&DeltaUnit::from_atom(own), atom),
            Entry::Point(point) => refers_to(&point.delta, atom),
        }
    }

    /// Whether this entry is a base unit, other than `atom`, whose dimension has `axis` as a
    /// factor: a base unit of a compound dimension relies on the base unit of each of its other
    /// factors.
    fn is_compound_base_over(&self, axis: &Dimension, atom: &UnitAtom) -> bool {
        match self {
            Entry::Delta(own) => {
                own != atom
                    && matches!(own.kind, AtomKind::Base)
                    && own
                        .dimension
                        .irreducible_factors()
                        .iter()
                        .any(|(factor, _)| factor == axis)
            }
            Entry::Point(_) => false,
        }
    }
}

/// Interned prefixed atoms, keyed by (stem id, prefix name), so `km`, `kilometer`,
/// and `kmeter` share one atom.
type PrefixedCache = HashMap<(UnitId, Box<str>), UnitAtom>;

/// A mutable namespace and factory for named units.
///
/// Instance-based: multiple registries coexist. Units from different
/// registries cannot be mixed; the mismatch is detected via the [`UnitRegistryId`]
/// carried by every atom.
///
/// # Identifiers
///
/// Unit and prefix names, symbols, and aliases are identifiers: any run of characters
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
/// ```
/// use inchworm_dimensions::DimRegistry;
/// use inchworm_units::{BaseDef, UnitRegistry};
///
/// let mut dims = DimRegistry::new("lengths");
/// let length = dims.add_base("length", Some("L")).unwrap();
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
/// let length = dims.add_base("length", Some("L")).unwrap();
/// let mass = dims.add_base("mass", Some("M")).unwrap();
/// let mut units = UnitRegistry::new("mks", dims);
/// units.add_prefix("kilo", "k", 1e3, "si").unwrap();
///
/// let m = units.add_base(BaseDef::new("meter", "m", &length).prefixes(&["si"])).unwrap();
/// let kg = units.add_base(BaseDef::new("gram", "g", &mass).prefixes(&["si"]).prefixed("kilo")).unwrap();
/// let km = units.add_derived(DerivedDef::new("kilometer", "km", &m).scale(1e3)).unwrap();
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
    entries: HashMap<Box<str>, Entry>,
    /// Every symbol and alias, mapped to its unit's name (both look-alike folded).
    by_ident: HashMap<Box<str>, Box<str>>,
    bases: HashMap<Dimension, UnitAtom>,
    prefixes: HashMap<Box<str>, Prefix>,
    prefix_by_symbol: HashMap<Box<str>, Box<str>>,
    prefixed: RwLock<PrefixedCache>,
    systems: BTreeMap<Box<str>, System>,
    default_system: Option<Box<str>>,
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
            entries: HashMap::new(),
            by_ident: HashMap::new(),
            bases: HashMap::new(),
            prefixes: HashMap::new(),
            prefix_by_symbol: HashMap::new(),
            prefixed: RwLock::new(HashMap::new()),
            systems: BTreeMap::new(),
            default_system: None,
        }
    }

    /// Creates a new [`UnitRegistry`] from the source definitions in TOML format.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::DefinitionFile`] if the source is not valid TOML, does not match the
    /// schema, or has an unsupported schema version.
    /// Returns [`UnitError::CyclicDefinition`] if definitions refer to each other in a cycle.
    /// Returns [`UnitError::Dimension`] wrapping
    /// [`UnknownDimension`](inchworm_dimensions::DimensionError::UnknownDimension) if a base
    /// unit's dimension is not in `dims`.
    /// Returns any error of [`add_prefix`](Self::add_prefix), [`add_base`](Self::add_base),
    /// [`add_derived`](Self::add_derived), or [`add_point`](Self::add_point) for an entry,
    /// such as [`UnitError::DuplicateName`] or [`UnitError::UnknownUnit`]; a point unit's
    /// `delta` that is itself a point unit is [`UnitError::NotComposable`].
    #[cfg(feature = "toml")]
    pub fn from_toml_str(src: &str, dims: impl Into<Arc<DimRegistry>>) -> Result<Self, UnitError> {
        load_registry(src, dims)
    }

    /// Creates a new [`UnitRegistry`] with the source definitions from the TOML file at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::DefinitionFile`] if the source is not valid TOML, does not match the
    /// schema, or has an unsupported schema version.
    /// Returns [`UnitError::CyclicDefinition`] if definitions refer to each other in a cycle.
    /// Returns [`UnitError::Dimension`] wrapping
    /// [`UnknownDimension`](inchworm_dimensions::DimensionError::UnknownDimension) if a base
    /// unit's dimension is not in `dims`.
    /// Returns any error of [`add_prefix`](Self::add_prefix), [`add_base`](Self::add_base),
    /// [`add_derived`](Self::add_derived), or [`add_point`](Self::add_point) for an entry,
    /// such as [`UnitError::DuplicateName`] or [`UnitError::UnknownUnit`]; a point unit's
    /// `delta` that is itself a point unit is [`UnitError::NotComposable`].
    #[cfg(feature = "toml")]
    pub fn from_toml_file(
        path: &std::path::Path,
        dims: impl Into<Arc<DimRegistry>>,
    ) -> Result<Self, UnitError> {
        let src = std::fs::read_to_string(path)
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

    fn find_entry(&self, name_or_symbol: &str) -> Option<&Entry> {
        let key = lookup_key(name_or_symbol);
        self.entries.get(key.as_ref()).or_else(|| {
            self.by_ident
                .get(key.as_ref())
                .and_then(|canonical| self.entries.get(canonical))
        })
    }

    /// Returns the unit named `name_or_symbol` (`meter` or `m`), or its prefixed form
    /// (`kilometer` or `km`), or `None`. Look-alike code points are folded
    /// (see [`Identifiers`](Self#identifiers)), so `µm` and `μm` find the same unit.
    pub fn get(&self, name_or_symbol: &str) -> Option<Unit> {
        self.resolve_ident(name_or_symbol).ok()
    }

    /// Returns this registry's base units, one per axis: per irreducible dimension that has a unit.
    pub fn base_units(&self) -> impl Iterator<Item = DeltaUnit> + '_ {
        self.bases.values().map(DeltaUnit::from_atom)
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
    /// let length = dims.add_base("length", None).unwrap();
    /// let mass = dims.add_base("mass", None).unwrap();
    /// let time = dims.add_base("time", None).unwrap();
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
        let atom = self.bases.get(dimension)?;
        let mut unit = DeltaUnit::from_atom(atom);
        let mut axis_exp = Exp::ONE;
        for (factor, exp) in atom.dimension.irreducible_factors() {
            if &factor == dimension {
                axis_exp = exp;
                continue;
            }
            // `/` and `pow` panic only on exponent overflow. These exponents come from the
            // canonical form of a dimension that was built without overflowing, and the
            // atoms divided out are distinct from the base unit's own.
            unit = unit / self.base_unit(&factor)?.pow(exp);
        }
        Some(if axis_exp == Exp::ONE {
            unit
        } else {
            unit.recip()
        })
    }

    fn find_prefix(&self, name: &str) -> Result<&Prefix, UnitError> {
        let key = lookup_key(name);
        self.prefixes
            .get(key.as_ref())
            .or_else(|| {
                self.prefix_by_symbol
                    .get(key.as_ref())
                    .and_then(|canonical| self.prefixes.get(canonical))
            })
            .ok_or_else(|| UnitError::UnknownPrefix {
                name: name.into(),
                registry: self.name().into(),
            })
    }
}

// ---- insertion (mutation) ----
impl UnitRegistry {
    /// Unchecked: stores the atom. Callers must validate the name,
    /// symbol, aliases, and every other input first.
    fn insert_entry(&mut self, entry: Entry) {
        let key = lookup_key(entry.name());
        self.by_ident
            .insert(lookup_key(entry.symbol()).into(), key.as_ref().into());
        for alias in entry.aliases() {
            self.by_ident
                .insert(lookup_key(alias).into(), key.as_ref().into());
        }
        self.entries.insert(key.as_ref().into(), entry);
    }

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
        self.insert_entry(Entry::Delta(atom.clone()));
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
        self.insert_entry(Entry::Delta(atom.clone()));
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
        self.insert_entry(Entry::Point(atom));
        unit
    }
}

// ---- validation ----
impl UnitRegistry {
    fn is_unit_taken(&self, candidate: &str) -> bool {
        let key = lookup_key(candidate);
        self.entries.contains_key(key.as_ref()) || self.by_ident.contains_key(key.as_ref())
    }

    fn is_prefix_name(&self, candidate: &str) -> bool {
        self.prefixes.contains_key(lookup_key(candidate).as_ref())
    }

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

        let duplicate = |taken: &str| UnitError::DuplicateName {
            name: taken.into(),
            registry: self.name().into(),
        };

        if self.is_unit_taken(name) || self.is_prefix_name(name) {
            return Err(duplicate(name));
        }
        if self.is_unit_taken(symbol) {
            return Err(duplicate(symbol));
        }
        for alias in aliases {
            if self.is_unit_taken(alias) || self.is_prefix_name(alias) {
                return Err(duplicate(alias));
            }
        }

        let mut seen = HashSet::from([lookup_key(name), lookup_key(symbol)]);
        for alias in aliases {
            if !seen.insert(lookup_key(alias)) {
                return Err(duplicate(alias));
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
        let uncovered: Vec<(Dimension, Exp)> = dimension
            .irreducible_factors()
            .into_iter()
            .filter(|(factor, _)| !self.bases.contains_key(factor))
            .collect();
        match uncovered.as_slice() {
            [(axis, exp)] if *exp == Exp::ONE || *exp == -Exp::ONE => Ok(axis.clone()),
            [] if dimension.is_irreducible() => Err(UnitError::DuplicateBase {
                name: name.into(),
                existing: self.bases[dimension].name.to_string(),
                registry: self.name().into(),
            }),
            _ => Err(UnitError::InvalidBaseDimension {
                name: name.into(),
                registry: self.name().into(),
            }),
        }
    }

    fn validate_scale(&self, name: &str, scale: f64) -> Result<Scale, UnitError> {
        Scale::new(scale).ok_or_else(|| UnitError::InvalidScale {
            name: name.into(),
            registry: self.name().into(),
            scale,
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

    fn is_prefix_taken(&self, candidate: &str) -> bool {
        let key = lookup_key(candidate);
        self.prefixes.contains_key(key.as_ref()) || self.prefix_by_symbol.contains_key(key.as_ref())
    }

    fn validate_prefix(&self, name: &str, symbol: &str) -> Result<(), UnitError> {
        validate_ident(name)?;
        validate_ident(symbol)?;
        if self.is_prefix_taken(name) || self.is_unit_taken(name) {
            Err(UnitError::DuplicateName {
                name: name.into(),
                registry: self.name().into(),
            })
        } else if self.is_prefix_taken(symbol) {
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
            .find(|family| !self.prefixes.values().any(|p| &p.family == *family))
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
    /// or symbol is already a unit name, symbol, or alias; if the name or an alias is a prefix
    /// name; if an alias repeats the name, symbol, or another alias; or if an alias of a
    /// prefixed base's stem is the base's name or symbol.
    /// Returns [`UnitError::UnknownPrefix`] if a prefixed base's prefix is not in the registry.
    /// Returns [`UnitError::UnknownPrefixFamily`] if a family in [`BaseDef::prefixes`] has no
    /// registered prefix.
    /// Returns [`UnitError::PrefixNotAccepted`] if a prefixed base's prefix belongs to a family
    /// the unit does not take.
    /// Returns [`UnitError::ScaleOutOfRange`] if a prefixed base's stem scale (the reciprocal of
    /// the prefix factor) overflows or underflows.
    /// Returns [`UnitError::Dimension`] wrapping
    /// [`DimensionError::CrossRegistry`](inchworm_dimensions::DimensionError::CrossRegistry)
    /// if the dimension comes from another dimension registry.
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
        let scale =
            prefix
                .factor
                .checked_pow(Exp::int(-1))
                .ok_or_else(|| UnitError::ScaleOutOfRange {
                    unit: stem_name.to_string(),
                })?;

        let atom = self.insert_base(&name, &symbol, dimension, axis, &[], &[]);
        let base = DeltaUnit::from_atom(&atom);
        let expansion = Expansion::new(stem_name, &base, scale)
            .expect("a base atom expands to itself, the reciprocal was validated above");
        let stem = self.insert_derived(
            stem_name,
            stem_symbol,
            expansion,
            def.prefix_families(),
            def.aliases(),
        );
        self.prefixed
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((stem.id, prefix.name.clone()), atom.clone());
        Ok(base)
    }

    /// Adds a derived (delta) unit: `1 unit = scale × definition`
    /// (`km := 1e3 × m`, `J := 1 × kg·m²/s²`). Its dimension is the definition's.
    ///
    /// A definition built with [`DerivedDef::from_expr`] is parsed here, against this registry;
    /// its numbers are factors (`3600 s`, `1/12 ft`), multiplied into the scale.
    ///
    /// Prefixes must be added before the units that take their families.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::InvalidName`] if the name, symbol, or an alias is not an identifier.
    /// Returns [`UnitError::DuplicateName`] if the name, symbol, or an alias is already a unit
    /// name, symbol, or alias; if the name or an alias is a prefix name; or if an alias repeats
    /// the name, symbol, or another alias.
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
    /// Returns [`UnitError::InvalidScale`] if the scale, times the expression's numeric factor,
    /// is not positive, finite, and normal (`0 m`, `1e400 m`).
    /// Returns [`UnitError::ScaleOutOfRange`] if the definition's scale, or its product with the
    /// scale, overflows or underflows.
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
        let scale = self.validate_scale(def.name(), factor * def.scale_factor())?;
        let expansion = Expansion::new(def.name(), &delta, scale)?;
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
    /// name, symbol, or alias; if the name or an alias is a prefix name; or if an alias repeats
    /// the name, symbol, or another alias.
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

    /// Adds a prefix such as `kilo`/`k` with factor `1e3`.
    ///
    /// A prefix symbol may equal a unit symbol (`m` is both milli and meter).
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::InvalidName`] if `name`, `symbol`, or `family` is not an identifier.
    /// Returns [`UnitError::DuplicateName`] if `name` is already a prefix name or symbol or a
    /// unit name, symbol, or alias, or `symbol` is already a prefix name or symbol.
    /// Returns [`UnitError::InvalidScale`] if `factor` is not positive, finite, and normal.
    pub fn add_prefix(
        &mut self,
        name: &str,
        symbol: &str,
        factor: f64,
        family: &str,
    ) -> Result<(), UnitError> {
        self.validate_prefix(name, symbol)?;
        let scale = self.validate_scale(name, factor)?;
        validate_ident(family)?;
        let prefix = Prefix {
            name: name.into(),
            symbol: symbol.into(),
            factor: scale,
            family: family.into(),
        };
        let key = lookup_key(name);
        self.prefixes.insert(key.as_ref().into(), prefix);
        self.prefix_by_symbol
            .insert(lookup_key(symbol).into(), key.as_ref().into());
        Ok(())
    }

    /// The names of the registered units that depend on `atom`, sorted: units that expand to
    /// it, point units measured on it, and base units of compound dimensions whose other
    /// factors include the axis `atom` is the base unit of.
    fn dependents(&self, atom: &UnitAtom) -> Vec<String> {
        let axis = self
            .bases
            .iter()
            .find(|(_, base)| base.id == atom.id)
            .map(|(axis, _)| axis);
        let mut names: Vec<String> = self
            .entries
            .values()
            .filter(|entry| {
                entry.depends_on(atom)
                    || axis.is_some_and(|axis| entry.is_compound_base_over(axis, atom))
            })
            .map(|entry| entry.name().to_string())
            .collect();
        names.extend(
            self.systems
                .values()
                .filter(|system| {
                    system
                        .units()
                        .iter()
                        .chain(system.preferred_units())
                        .any(|unit| refers_to(unit, atom))
                })
                .map(|system| format!("system {}", system.name())),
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
    /// Returns [`UnitError::RemovalBlocked`] if registered units or systems depend on it:
    /// derived units that expand to it, point units measured on it, base units of compound
    /// dimensions that rely on it, or systems that use it. `dependents` lists their names, sorted.
    pub fn remove(&mut self, ident: &str) -> Result<Option<Unit>, UnitError> {
        let Some(entry) = self.find_entry(ident) else {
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
        let key: Box<str> = lookup_key(entry.name()).into();
        let entry = self.entries.remove(&key).expect("found above");
        self.by_ident.remove(lookup_key(entry.symbol()).as_ref());
        for alias in entry.aliases() {
            self.by_ident.remove(lookup_key(alias).as_ref());
        }
        if let Entry::Delta(atom) = &entry {
            if matches!(atom.kind, AtomKind::Base) {
                self.bases.retain(|_, base| base.id != atom.id);
            }
            self.prefixed
                .get_mut()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|(stem, _), _| stem != &atom.id);
        }
        Ok(Some(entry.to_unit()))
    }
}

/// The first unit in `units` whose dimension equals an earlier one's, with that earlier unit.
fn first_shared_dimension(units: &[DeltaUnit]) -> Option<(&DeltaUnit, &DeltaUnit)> {
    let mut seen: HashMap<&Dimension, &DeltaUnit> = HashMap::new();
    units.iter().find_map(|unit| {
        seen.insert(unit.dimension(), unit)
            .map(|earlier| (unit, earlier))
    })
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
        if self.systems.contains_key(system.name()) {
            return Err(UnitError::DuplicateName {
                name: system.name().into(),
                registry: self.name().into(),
            });
        }
        for unit in system.units().iter().chain(system.preferred_units()) {
            self.validate_registry(unit)?;
        }
        for unit in system.units() {
            if !unit.dimension().is_irreducible() {
                return Err(UnitError::InvalidSystemUnit {
                    system: system.name().into(),
                    unit: unit.to_string(),
                });
            }
        }
        for units in [system.units(), system.preferred_units()] {
            if let Some((unit, existing)) = first_shared_dimension(units) {
                return Err(UnitError::DuplicateSystemUnit {
                    system: system.name().into(),
                    unit: unit.to_string(),
                    existing: existing.to_string(),
                });
            }
        }
        self.systems.insert(system.name().into(), system);
        Ok(())
    }

    pub fn system(&self, name: &str) -> Option<&System> {
        self.systems.get(name)
    }

    pub fn default_system(&self) -> Option<&System> {
        self.default_system
            .as_deref()
            .and_then(|name| self.systems.get(name))
    }

    pub fn set_default_system(&mut self, name: &str) -> Result<(), UnitError> {
        if !self.systems.contains_key(name) {
            return Err(UnitError::UnknownSystem {
                name: name.into(),
                registry: self.name().into(),
            });
        }
        self.default_system = Some(name.into());
        Ok(())
    }
}

// ---- prefix cache ----
impl UnitRegistry {
    // `prefixed` is a memo of interned atoms. It grows under the lock and is pruned only by
    // `remove`, under `&mut self`, so it is still consistent after a thread panics while
    // holding the lock.
    fn prefixed_read(&self) -> RwLockReadGuard<'_, PrefixedCache> {
        self.prefixed.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn prefixed_write(&self) -> RwLockWriteGuard<'_, PrefixedCache> {
        self.prefixed
            .write()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn prefixed_atom(&self, prefix: &Prefix, stem: &UnitAtom) -> Result<UnitAtom, UnitError> {
        let key = (stem.id, prefix.name.clone());
        if let Some(atom) = self.prefixed_read().get(&key) {
            return Ok(atom.clone());
        }
        let atom_name = format!("{}{}", prefix.name, stem.name);
        let expansion = Expansion::new(&atom_name, &DeltaUnit::from_atom(stem), prefix.factor)?;
        Ok(self
            .prefixed_write()
            .entry(key)
            .or_insert_with(|| {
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
                UnitAtom::new(data)
            })
            .clone())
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
    /// Returns [`UnitError::ScaleOutOfRange`] if the `expr`'s scale overflows or underflows.
    pub fn parse(&self, expr: &str) -> Result<Unit, UnitError> {
        parse_unit_expr(expr, &|name| self.resolve_ident(name))
    }

    /// Parses a definition expression, numeric factors allowed (`3600 s`).
    pub(crate) fn parse_definition(&self, expr: &str) -> Result<UnitExpression, UnitError> {
        parse_definition(expr, &|name| self.resolve_ident(name))
    }

    /// Resolves one identifier: an exact name or symbol first, then a prefix
    /// followed by a stem that takes the prefix's family (`km` = `k` + `m`), longest prefix first.
    fn resolve_ident(&self, ident: &str) -> Result<Unit, UnitError> {
        if let Some(entry) = self.find_entry(ident) {
            return Ok(entry.to_unit());
        }
        let mut refusal = None;
        for (split, _) in ident.char_indices().rev().filter(|&(split, _)| split > 0) {
            let (prefix, stem) = ident.split_at(split);
            let Ok(prefix) = self.find_prefix(prefix) else {
                continue;
            };
            match self.find_entry(stem) {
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
        Err(refusal.unwrap_or_else(|| UnitError::UnknownUnit {
            name: ident.into(),
            registry: self.name().into(),
        }))
    }
}

#[cfg(test)]
mod tests;
