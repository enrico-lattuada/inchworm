//! The [`DeltaUnit`] value type: a composable (linear) unit.
//!
//! A delta unit is a reduced product of unit atoms (`m`, `kg*m^2*s^-2`) plus
//! its cached [`Dimension`]. A value in it is an amount or a difference, so it
//! can be multiplied, divided and raised to powers.

use inchworm_dimensions::{CompatPolicy, Dimension, Exp};
use std::fmt;

use crate::{
    Converter, UnitError, UnitForm, UnitRegistryId,
    atom::{AtomKind, UnitAtom},
    atom_ids::check_same_registry,
    converter::{Endpoint, converter_between},
    error::unwrap_or_panic,
    factor::Factor,
};

/// A composable unit: a reduced product of unit-atom powers with its cached
/// [`Dimension`].
///
/// Values are self-contained ([`Arc`](std::sync::Arc)-backed) and never need
/// the [`UnitRegistry`](crate::UnitRegistry) that produced them. `==` is
/// structural: two units are equal iff they have the same atoms at the same
/// powers, so `J` and `kg*m^2*s^-2` are different units even though their
/// dimensions are equal.
///
/// # Examples
///
/// ```
/// use inchworm_dimensions::DimRegistry;
/// use inchworm_units::{BaseDef, DeltaUnit, UnitRegistry};
///
/// let mut dims = DimRegistry::new("mechanics");
/// let length = dims.add_base("length").unwrap();
/// let time = dims.add_base("time").unwrap();
/// let mut units = UnitRegistry::new("si", dims);
/// let m = units.add_base(BaseDef::new("meter", "m", &length)).unwrap();
/// let s = units.add_base(BaseDef::new("second", "s", &time)).unwrap();
///
/// let speed = m.try_div(&s).unwrap();
/// assert_eq!(speed.to_string(), "m/s");
/// assert_eq!(speed.dimension(), &length.try_div(&time).unwrap());
/// assert_eq!(m.try_div(&m).unwrap(), DeltaUnit::dimensionless());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DeltaUnit {
    factors: UnitForm,
    dimension: Dimension,
}

// ---- instantiation ----
impl DeltaUnit {
    /// Returns the dimensionless unit `1`: no factors and a dimensionless dimension.
    /// It belongs to no registry, so it combines with units of any registry.
    pub fn dimensionless() -> Self {
        Self {
            factors: UnitForm::empty(),
            dimension: Dimension::dimensionless(),
        }
    }

    /// Returns the unit made of `atom` alone, at power 1.
    /// The dimension is read from the atom, so this is the same for every atom kind.
    pub(crate) fn from_atom(atom: &UnitAtom) -> Self {
        Self {
            factors: UnitForm::single(atom, Exp::ONE),
            dimension: atom.dimension.clone(),
        }
    }
}

// ---- accessors ----
impl DeltaUnit {
    /// The stored factors (what `Display` prints).
    pub fn factors(&self) -> &UnitForm {
        &self.factors
    }

    /// This unit's dimension: the product of its factors' dimensions.
    pub fn dimension(&self) -> &Dimension {
        &self.dimension
    }

    /// Returns the [`UnitRegistryId`] of the registry whose atoms make up `self`,
    /// or `None` for the dimensionless unit.
    pub fn registry_id(&self) -> Option<UnitRegistryId> {
        self.factors
            .entries()
            .first()
            .map(|(unit_atom, _)| unit_atom.registry_id)
    }
}

// ---- algebra ----
impl DeltaUnit {
    /// Multiplies `self` by `rhs`, adding the exponents of shared atoms
    /// and dropping any that cancel to zero.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::Dimension`] wrapping
    /// [`ExponentOverflow`](inchworm_dimensions::DimensionError::ExponentOverflow)
    /// if combining exponents overflows.
    /// Returns [`UnitError::CrossRegistry`] if `self` and `rhs` were built by different unit registries.
    pub fn try_mul(&self, rhs: &Self) -> Result<Self, UnitError> {
        check_same_registry(self.registry_id(), rhs.registry_id())?;
        Ok(Self {
            factors: self.factors.mul(&rhs.factors)?,
            dimension: self.dimension().try_mul(rhs.dimension())?,
        })
    }

    /// Returns the reciprocal of `self`, with every exponent negated (`s` → `s^-1`).
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::Dimension`] wrapping
    /// [`ExponentOverflow`](inchworm_dimensions::DimensionError::ExponentOverflow)
    /// if computing the reciprocal of an atom's exponents overflows.
    pub fn try_recip(&self) -> Result<Self, UnitError> {
        Ok(Self {
            factors: self.factors.recip()?,
            dimension: self.dimension().try_recip()?,
        })
    }

    /// Delegates to [`try_recip`](Self::try_recip).
    ///
    /// # Panics
    ///
    /// Panics with the error message if negating an atom's exponent overflows.
    #[track_caller]
    pub fn recip(&self) -> Self {
        unwrap_or_panic(self.try_recip())
    }

    /// Divides `self` by `rhs`.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::Dimension`] wrapping
    /// [`ExponentOverflow`](inchworm_dimensions::DimensionError::ExponentOverflow)
    /// if combining exponents overflows.
    /// Returns [`UnitError::CrossRegistry`] if `self` and `rhs` were built by different unit registries.
    pub fn try_div(&self, rhs: &Self) -> Result<Self, UnitError> {
        self.try_mul(&rhs.try_recip()?)
    }

    /// Raises `self` to the power of `e`;
    /// `e = 0` gives the dimensionless unit.
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::Dimension`] wrapping
    /// [`ExponentOverflow`](inchworm_dimensions::DimensionError::ExponentOverflow)
    /// if multiplying an atom's exponent by `e` overflows.
    pub fn try_pow(&self, e: Exp) -> Result<Self, UnitError> {
        Ok(Self {
            factors: self.factors.pow(e)?,
            dimension: self.dimension().try_pow(e)?,
        })
    }

    /// Delegates to [`try_pow`](Self::try_pow).
    ///
    /// # Panics
    ///
    /// Panics with the error message if multiplying an atom's exponent by `e` overflows.
    #[track_caller]
    pub fn pow(&self, e: Exp) -> Self {
        unwrap_or_panic(self.try_pow(e))
    }
}

/// The numerical factor of one atom relative to base units
/// (`1 atom = numerical factor × base`).
fn atom_numerical_factor(atom: &UnitAtom) -> Factor {
    match &atom.kind {
        AtomKind::Base => Factor::ONE,
        AtomKind::Derived(expansion) => expansion.numerical_factor(),
    }
}

/// The base units of one atom (`1 atom = numerical factor × base`).
fn expand_atom_base(atom: &UnitAtom) -> DeltaUnit {
    match &atom.kind {
        AtomKind::Base => DeltaUnit::from_atom(atom),
        AtomKind::Derived(expansion) => expansion.base().clone(),
    }
}

// ---- operators ----
/// Multiplies two units, delegating to [`DeltaUnit::try_mul`].
///
/// # Panics
///
/// Panics on cross-registry mixing or exponent overflow, the same two cases
/// [`DeltaUnit::try_mul`] returns as errors.
impl std::ops::Mul for &DeltaUnit {
    type Output = DeltaUnit;
    #[track_caller]
    fn mul(self, rhs: &DeltaUnit) -> Self::Output {
        unwrap_or_panic(self.try_mul(rhs))
    }
}

/// Delegates to the `&DeltaUnit * &DeltaUnit` impl; panics under the same conditions.
impl std::ops::Mul for DeltaUnit {
    type Output = DeltaUnit;
    #[track_caller]
    fn mul(self, rhs: DeltaUnit) -> Self::Output {
        &self * &rhs
    }
}

/// Delegates to the `&DeltaUnit * &DeltaUnit` impl; panics under the same conditions.
impl std::ops::Mul<&DeltaUnit> for DeltaUnit {
    type Output = DeltaUnit;
    #[track_caller]
    fn mul(self, rhs: &DeltaUnit) -> Self::Output {
        &self * rhs
    }
}

/// Delegates to the `&DeltaUnit * &DeltaUnit` impl; panics under the same conditions.
impl std::ops::Mul<DeltaUnit> for &DeltaUnit {
    type Output = DeltaUnit;
    #[track_caller]
    fn mul(self, rhs: DeltaUnit) -> Self::Output {
        self * &rhs
    }
}

/// Divides two units, delegating to [`DeltaUnit::try_div`].
///
/// # Panics
///
/// Panics on cross-registry mixing or exponent overflow, the same two cases
/// [`DeltaUnit::try_div`] returns as errors.
impl std::ops::Div for &DeltaUnit {
    type Output = DeltaUnit;
    #[track_caller]
    fn div(self, rhs: &DeltaUnit) -> Self::Output {
        unwrap_or_panic(self.try_div(rhs))
    }
}

/// Delegates to the `&DeltaUnit / &DeltaUnit` impl; panics under the same conditions.
impl std::ops::Div for DeltaUnit {
    type Output = DeltaUnit;
    #[track_caller]
    fn div(self, rhs: DeltaUnit) -> Self::Output {
        &self / &rhs
    }
}

/// Delegates to the `&DeltaUnit / &DeltaUnit` impl; panics under the same conditions.
impl std::ops::Div<&DeltaUnit> for DeltaUnit {
    type Output = DeltaUnit;
    #[track_caller]
    fn div(self, rhs: &DeltaUnit) -> Self::Output {
        &self / rhs
    }
}

/// Delegates to the `&DeltaUnit / &DeltaUnit` impl; panics under the same conditions.
impl std::ops::Div<DeltaUnit> for &DeltaUnit {
    type Output = DeltaUnit;
    #[track_caller]
    fn div(self, rhs: DeltaUnit) -> Self::Output {
        self / &rhs
    }
}

// ---- transformation ----
impl DeltaUnit {
    /// The numerical factor of this unit relative to base units, the product of its factors'
    /// numerical factors: `1 self = numerical factor × base`.
    ///
    /// # Errors
    /// Returns [`UnitError::NumericalFactorOutOfRange`] if the numerical factor
    /// relative to the base units overflows or underflows.
    pub(crate) fn numerical_factor(&self) -> Result<Factor, UnitError> {
        self.factors
            .entries()
            .iter()
            .try_fold(Factor::ONE, |product, (atom, exp)| {
                atom_numerical_factor(atom)
                    .checked_pow(*exp)
                    .and_then(|factor| product.checked_mul(factor))
            })
            .ok_or_else(|| UnitError::NumericalFactorOutOfRange {
                unit: self.to_string(),
            })
    }

    /// Expands every factor's base down to base units: `1 self = numerical factor × base`.
    ///
    /// # Errors
    /// Returns [`UnitError::Dimension`] wrapping
    /// [`ExponentOverflow`](inchworm_dimensions::DimensionError::ExponentOverflow)
    /// if combining exponents overflows.
    pub(crate) fn base(&self) -> Result<DeltaUnit, UnitError> {
        self.factors
            .entries()
            .iter()
            .try_fold(DeltaUnit::dimensionless(), |base, (atom, exp)| {
                base.try_mul(&expand_atom_base(atom).try_pow(*exp)?)
            })
    }

    /// Expands every factor down to base units: `1 self = numerical factor × base`.
    ///
    /// # Errors
    /// Returns [`UnitError::Dimension`] wrapping
    /// [`ExponentOverflow`](inchworm_dimensions::DimensionError::ExponentOverflow)
    /// if combining exponents overflows.
    /// Returns [`UnitError::NumericalFactorOutOfRange`] if the numerical factor
    /// relative to the base units overflows or underflows.
    pub fn to_base(&self) -> Result<(f64, Self), UnitError> {
        Ok((self.numerical_factor()?.value(), self.base()?))
    }
}

// ---- conversion ----
impl DeltaUnit {
    /// Builds a reusable [`Converter`] from readings in `self` to readings in `target`.
    ///
    /// Delta units convert by a factor only (`km/h → m/s`).
    ///
    /// # Errors
    ///
    /// Returns [`UnitError::CrossRegistry`] if `self` and `target` come from different registries.
    /// Returns [`UnitError::IncompatibleDimensions`] if their base signatures differ
    /// (`m → s`).
    /// Returns [`UnitError::PartiallyCompatibleDimensions`] if they share a base signature
    /// but are different kinds (`N·m/rad` as torque → `J`); use
    /// [`converter_to_with`](Self::converter_to_with) to permit such pairs.
    /// Returns [`UnitError::NumericalFactorOutOfRange`] if either unit's numerical factor
    /// relative to the base units overflows or underflows.
    /// Returns [`UnitError::ConversionOutOfRange`] if the conversion factor or offset is
    /// not representable.
    pub fn converter_to(&self, target: &Self) -> Result<Converter, UnitError> {
        converter_between(
            Endpoint::of_delta(self),
            Endpoint::of_delta(target),
            &CompatPolicy::strict(),
        )
    }

    /// Builds a reusable [`Converter`] from readings in `self` to readings in `target`, like
    /// [`converter_to`](Self::converter_to), but treating partially compatible dimensions as
    /// compatible when `policy` permits them.
    ///
    /// Partially compatible units have the same base signature but differ by a named
    /// dimensionless kind: `N·m/rad` (torque) and `J` (energy). Under a policy with
    /// [`CompatRule::Pair`](inchworm_dimensions::CompatRule::Pair) of torque and energy they
    /// convert as if that kind were absent: the factor is the ratio of the units' numerical
    /// factors relative to base units, in which the base unit of the kind (the radian) counts
    /// as 1. So
    /// `N·m/rad → J` has factor 1, and `N·m/° → J` has factor 180/π.
    ///
    /// [`converter_to`](Self::converter_to) is this method with [`CompatPolicy::strict`].
    ///
    /// # Errors
    ///
    /// As [`converter_to`](Self::converter_to), except that
    /// [`UnitError::PartiallyCompatibleDimensions`] is returned only for pairs `policy` does not
    /// permit.
    pub fn converter_to_with(
        &self,
        target: &Self,
        policy: &CompatPolicy,
    ) -> Result<Converter, UnitError> {
        converter_between(Endpoint::of_delta(self), Endpoint::of_delta(target), policy)
    }
}

impl fmt::Display for DeltaUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.factors.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        UnitRegistryId,
        factor::Factor,
        test_utils::{assert_factor_close, errors_match, make_atom, make_derived_atom},
    };
    use inchworm_dimensions::DimRegistry;

    #[test]
    fn delta_unit_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<DeltaUnit>();
    }

    mod dimensionless {
        use super::*;

        #[test]
        fn has_no_factors_and_dimensionless_dimension() {
            let unit = DeltaUnit::dimensionless();
            assert!(unit.factors.is_empty());
            assert!(unit.dimension.is_dimensionless());
        }

        #[test]
        fn has_no_registry_id() {
            assert!(DeltaUnit::dimensionless().registry_id().is_none());
        }
    }

    mod from_atom {
        use super::*;

        #[test]
        fn has_single_factor_and_atom_dimension() {
            let mut dim_reg = DimRegistry::new("test-reg");
            let dim = dim_reg.add_base("X").unwrap();
            let atom = make_atom(UnitRegistryId::next(), "x", dim.clone());
            let unit = DeltaUnit::from_atom(&atom);
            assert_eq!(unit.factors().entries(), [(atom, Exp::ONE)]);
            assert_eq!(*unit.dimension(), dim);
        }

        #[test]
        fn registry_id_is_the_atom_registry() {
            let atom = make_atom(UnitRegistryId::next(), "x", Dimension::dimensionless());
            let unit = DeltaUnit::from_atom(&atom);
            assert_eq!(unit.registry_id(), Some(atom.registry_id));
        }
    }

    struct MAndS {
        m: DeltaUnit,
        m_atom: UnitAtom,
        length: Dimension,
        s: DeltaUnit,
        s_atom: UnitAtom,
        time: Dimension,
    }

    fn m_and_s() -> MAndS {
        let mut dim_reg = DimRegistry::new("test-reg");
        let length = dim_reg.add_base("length").unwrap();
        let time = dim_reg.add_base("time").unwrap();
        let ureg_id = UnitRegistryId::next();
        let m_atom = make_atom(ureg_id, "m", length.clone());
        let s_atom = make_atom(ureg_id, "s", time.clone());
        let m = DeltaUnit::from_atom(&m_atom);
        let s = DeltaUnit::from_atom(&s_atom);
        MAndS {
            m,
            m_atom,
            length,
            s,
            s_atom,
            time,
        }
    }

    /// `m` and `s`, from two different unit registries.
    fn units_from_two_registries() -> (DeltaUnit, DeltaUnit) {
        let mut dim_reg_a = DimRegistry::new("test-reg-a");
        let length = dim_reg_a.add_base("length").unwrap();
        let mut dim_reg_b = DimRegistry::new("test-reg-b");
        let time = dim_reg_b.add_base("time").unwrap();
        let m = DeltaUnit::from_atom(&make_atom(UnitRegistryId::next(), "m", length));
        let s = DeltaUnit::from_atom(&make_atom(UnitRegistryId::next(), "s", time));
        (m, s)
    }

    mod try_mul {
        use super::*;

        #[test]
        fn combines_factors_and_dimension() {
            let MAndS {
                m, m_atom, length, ..
            } = m_and_s();
            let m2 = m.try_mul(&m).unwrap();
            assert_eq!(m2.factors().entries(), [(m_atom, Exp::int(2))]);
            assert_eq!(*m2.dimension(), length.try_pow(Exp::int(2)).unwrap());
        }

        #[test]
        fn dimensionless_combines_with_any_registry() {
            let m = m_and_s().m;
            assert_eq!(m.try_mul(&DeltaUnit::dimensionless()).unwrap(), m);
            assert_eq!(DeltaUnit::dimensionless().try_mul(&m).unwrap(), m);
        }

        #[test]
        fn err_on_cross_registry() {
            let (m, s) = units_from_two_registries();
            let actual = m.try_mul(&s).unwrap_err();
            let expected = UnitError::CrossRegistry {
                left: m.registry_id().unwrap(),
                right: s.registry_id().unwrap(),
            };
            assert!(errors_match(&actual, &expected));
        }
    }

    mod mul {
        use super::*;

        #[test]
        fn matches_try_mul() {
            let MAndS { m, s, .. } = m_and_s();
            assert_eq!(&m * &s, m.try_mul(&s).unwrap());
        }

        #[test]
        fn accepts_owned_and_borrowed_operands() {
            let MAndS { m, s, .. } = m_and_s();
            let expected = &m * &s;
            assert_eq!(m.clone() * s.clone(), expected);
            assert_eq!(m.clone() * &s, expected);
            assert_eq!(&m * s.clone(), expected);
        }

        #[test]
        #[should_panic(expected = "cannot mix units from registry")]
        fn panics_on_cross_registry() {
            let (m, s) = units_from_two_registries();
            let _ = &m * &s;
        }
    }

    mod try_div {
        use super::*;

        #[test]
        fn self_division_gives_dimensionless() {
            let m = m_and_s().m;
            assert_eq!(m.try_div(&m).unwrap(), DeltaUnit::dimensionless());
        }

        #[test]
        fn divides_factors_and_dimension() {
            let MAndS {
                m,
                m_atom,
                length,
                s,
                s_atom,
                time,
            } = m_and_s();
            let m_over_s = m.try_div(&s).unwrap();
            assert_eq!(
                m_over_s.factors().entries(),
                [(m_atom, Exp::int(1)), (s_atom, Exp::int(-1))]
            );
            assert_eq!(*m_over_s.dimension(), length.try_div(&time).unwrap());
        }
    }

    mod div {
        use super::*;

        #[test]
        fn matches_try_div() {
            let MAndS { m, s, .. } = m_and_s();
            assert_eq!(&m / &s, m.try_div(&s).unwrap());
        }

        #[test]
        fn accepts_owned_and_borrowed_operands() {
            let MAndS { m, s, .. } = m_and_s();
            let expected = &m / &s;
            assert_eq!(m.clone() / s.clone(), expected);
            assert_eq!(m.clone() / &s, expected);
            assert_eq!(&m / s.clone(), expected);
        }

        #[test]
        #[should_panic(expected = "cannot mix units from registry")]
        fn panics_on_cross_registry() {
            let (m, s) = units_from_two_registries();
            let _ = &m / &s;
        }
    }

    mod try_pow {
        use super::*;

        #[test]
        fn zero_gives_dimensionless() {
            let m = m_and_s().m;
            assert_eq!(m.try_pow(Exp::ZERO).unwrap(), DeltaUnit::dimensionless());
        }

        #[test]
        fn raises_factors_and_dimension() {
            let MAndS {
                m,
                m_atom,
                length,
                s,
                s_atom,
                time,
            } = m_and_s();
            let m_over_s = m.try_div(&s).unwrap();
            let squared_m_over_s = m_over_s.try_pow(Exp::int(2)).unwrap();
            assert_eq!(
                squared_m_over_s.factors().entries(),
                [(m_atom, Exp::int(2)), (s_atom, Exp::int(-2))]
            );
            assert_eq!(
                *squared_m_over_s.dimension(),
                length.try_div(&time).unwrap().try_pow(Exp::int(2)).unwrap()
            );
        }
    }

    mod try_recip {
        use super::*;

        #[test]
        fn negates_factors_and_inverts_dimension() {
            let MAndS {
                m, m_atom, length, ..
            } = m_and_s();
            let one_over_m = m.try_recip().unwrap();
            assert_eq!(one_over_m.factors().entries(), [(m_atom, Exp::int(-1))]);
            assert_eq!(*one_over_m.dimension(), length.try_recip().unwrap());
        }
    }

    mod pow {
        use super::*;

        #[test]
        fn matches_try_pow() {
            let MAndS { m, s, .. } = m_and_s();
            let m_over_s = m.try_div(&s).unwrap();
            let e = Exp::new(2, 3).unwrap();
            assert_eq!(m_over_s.pow(e), m_over_s.try_pow(e).unwrap());
        }

        #[test]
        #[should_panic(expected = "exponent arithmetic overflow")]
        fn panics_on_exponent_overflow() {
            let m = m_and_s().m;
            let huge = m.try_pow(Exp::int(i64::MAX)).unwrap();
            let _ = huge.pow(Exp::int(2));
        }
    }

    mod recip {
        use super::*;

        #[test]
        fn matches_try_recip() {
            let MAndS { m, s, .. } = m_and_s();
            let m_over_s = m.try_div(&s).unwrap();
            assert_eq!(m_over_s.recip(), m_over_s.try_recip().unwrap());
        }

        #[test]
        #[should_panic(expected = "exponent arithmetic overflow")]
        fn panics_on_exponent_overflow() {
            let m = m_and_s().m;
            let tiny = m.try_pow(Exp::int(i64::MIN)).unwrap();
            let _ = tiny.recip();
        }
    }

    struct Mks {
        m: DeltaUnit,
        kg: DeltaUnit,
        s: DeltaUnit,
        registry_id: UnitRegistryId,
    }

    fn mks() -> Mks {
        let mut dim_reg = DimRegistry::new("test-reg");
        let length = dim_reg.add_base("length").unwrap();
        let time = dim_reg.add_base("time").unwrap();
        let mass = dim_reg.add_base("mass").unwrap();
        let ureg_id = UnitRegistryId::next();
        let m_atom = make_atom(ureg_id, "m", length);
        let s_atom = make_atom(ureg_id, "s", time);
        let kg_atom = make_atom(ureg_id, "kg", mass);
        let m = DeltaUnit::from_atom(&m_atom);
        let s = DeltaUnit::from_atom(&s_atom);
        let kg = DeltaUnit::from_atom(&kg_atom);
        Mks {
            m,
            kg,
            s,
            registry_id: ureg_id,
        }
    }

    fn derive(
        registry_id: UnitRegistryId,
        symbol: &str,
        definition: &DeltaUnit,
        factor: f64,
    ) -> DeltaUnit {
        DeltaUnit::from_atom(&make_derived_atom(
            registry_id,
            symbol,
            definition,
            Factor::new(factor).unwrap(),
        ))
    }

    mod numerical_factor {
        use super::*;

        #[test]
        fn base_unit_has_numerical_factor_one() {
            let m = mks().m;
            assert_eq!(m.numerical_factor().unwrap(), Factor::ONE);
        }

        #[test]
        fn multiplies_numerical_factors() {
            let Mks {
                m, s, registry_id, ..
            } = mks();
            let km = derive(registry_id, "km", &m, 1e3);
            let h = derive(registry_id, "h", &s, 3600.0);
            let km_per_hour = km.try_div(&h).unwrap();
            assert_factor_close(
                km_per_hour.numerical_factor().unwrap().value(),
                1e3 / 3600.0,
            );
        }

        #[test]
        fn raises_numerical_factor_to_exponent() {
            let Mks { m, registry_id, .. } = mks();
            let km = derive(registry_id, "km", &m, 1e3);
            let km2 = km.try_pow(Exp::int(2)).unwrap();
            assert_factor_close(km2.numerical_factor().unwrap().value(), 1e6);
        }

        #[test]
        fn rejects_out_of_range_product() {
            let Mks { m, registry_id, .. } = mks();
            let huge = derive(registry_id, "huge", &m, 1e200);
            let squared = huge.try_pow(Exp::int(2)).unwrap();
            let actual = squared.numerical_factor().unwrap_err();
            let expected = UnitError::NumericalFactorOutOfRange {
                unit: squared.to_string(),
            };
            assert!(errors_match(&actual, &expected));
        }
    }

    mod to_base {
        use crate::BaseDef;

        use super::*;

        #[test]
        fn base_unit_expands_to_itself() {
            let m = mks().m;
            assert_eq!(m.to_base().unwrap(), (1.0, m));
        }

        #[test]
        fn dimensionless_expands_to_itself() {
            let unit = DeltaUnit::dimensionless();
            assert_eq!(unit.to_base().unwrap(), (1.0, DeltaUnit::dimensionless()));
        }

        #[test]
        fn derived_unit_expands_to_its_definition() {
            let Mks { m, registry_id, .. } = mks();
            let km = derive(registry_id, "km", &m, 1e3);
            let (factor, base) = km.to_base().unwrap();
            assert_factor_close(factor, 1e3);
            assert_eq!(base, m);
        }

        #[test]
        fn chained_definitions_multiply_numerical_factors() {
            let Mks {
                kg, registry_id, ..
            } = mks();
            let g = derive(registry_id, "g", &kg, 1e-3);
            let mg = derive(registry_id, "mg", &g, 1e-3);
            let (factor, base) = mg.to_base().unwrap();
            assert_factor_close(factor, 1e-6);
            assert_eq!(base, kg);
        }

        #[test]
        fn exponent_applies_to_numerical_factor_and_base() {
            let Mks { m, registry_id, .. } = mks();
            let km = derive(registry_id, "km", &m, 1e3);
            let km2 = km.try_pow(Exp::int(2)).unwrap();
            let (factor, base) = km2.to_base().unwrap();
            assert_factor_close(factor, 1e6);
            assert_eq!(base, m.try_pow(Exp::int(2)).unwrap());
        }

        #[test]
        fn compound_unit_expands_each_factor() {
            let Mks {
                m, s, registry_id, ..
            } = mks();
            let km = derive(registry_id, "km", &m, 1e3);
            let h = derive(registry_id, "h", &s, 3600.0);
            let km_per_hour = km.try_div(&h).unwrap();
            let (factor, base) = km_per_hour.to_base().unwrap();
            assert_factor_close(factor, 1e3 / 3600.0);
            assert_eq!(base, m.try_div(&s).unwrap());
        }

        #[test]
        fn dimensionless_definition_expands_to_one() {
            let percent = derive(
                UnitRegistryId::next(),
                "perc",
                &DeltaUnit::dimensionless(),
                0.01,
            );
            let (factor, base) = percent.to_base().unwrap();
            assert_factor_close(factor, 0.01);
            assert_eq!(base, DeltaUnit::dimensionless());
        }

        #[test]
        fn equivalent_units_share_base_form() {
            let Mks {
                m,
                kg,
                s,
                registry_id,
            } = mks();
            let newton_def = kg
                .try_mul(&m)
                .unwrap()
                .try_div(&s.try_pow(Exp::int(2)).unwrap())
                .unwrap();
            let newton = derive(registry_id, "N", &newton_def, 1.0);
            let joule_def = newton_def.try_mul(&m).unwrap();
            let joule = derive(registry_id, "J", &joule_def, 1.0);
            let newton_meter = newton.try_mul(&m).unwrap();
            assert_eq!(newton_meter.to_base().unwrap(), joule.to_base().unwrap());
        }

        #[test]
        fn works_without_the_registry() {
            let m = {
                use crate::UnitRegistry;
                let mut dim_reg = DimRegistry::new("test-reg");
                let length = dim_reg.add_base("length").unwrap();
                let mut unit_reg = UnitRegistry::new("test-ureg", dim_reg);
                unit_reg.add_base(BaseDef::new("m", "m", &length)).unwrap()
            };
            let (factor, base) = m.to_base().unwrap();
            assert_factor_close(factor, 1.0);
            assert_eq!(base, m);
        }

        #[test]
        fn rejects_out_of_range_numerical_factor() {
            let Mks { m, registry_id, .. } = mks();
            let huge = derive(registry_id, "huge", &m, 1e200);
            let squared = huge.try_pow(Exp::int(2)).unwrap();
            let actual = squared.to_base().unwrap_err();
            let expected = UnitError::NumericalFactorOutOfRange {
                unit: squared.to_string(),
            };
            assert!(errors_match(&actual, &expected));
        }
    }

    mod display {
        use super::*;

        #[test]
        fn delegates_to_factors() {
            let MAndS { m, s, .. } = m_and_s();
            let m_over_s = m.try_div(&s).unwrap();
            let squared_m_over_s = m_over_s.try_pow(Exp::int(2)).unwrap();
            let factors = squared_m_over_s.factors();
            assert_eq!(format!("{squared_m_over_s}"), format!("{factors}"));
            assert_eq!(format!("{squared_m_over_s:#}"), format!("{factors:#}"));
        }
    }

    mod converter_to {
        use crate::test_utils::{mks_registry, parse_delta};

        #[test]
        fn converts_between_delta_units() {
            let ureg = mks_registry();
            let m = parse_delta(&ureg, "m");
            let km = parse_delta(&ureg, "km");
            let converter = km.converter_to(&m).unwrap();
            assert_eq!(converter.apply(1.0), 1e3);
        }
    }

    mod converter_to_with {
        use crate::test_utils::{assert_close, mks_registry, parse_delta};
        use inchworm_dimensions::{CompatPolicy, CompatRule};

        #[test]
        fn converts_a_permitted_pair() {
            let ureg = mks_registry();
            let joule_per_rad = parse_delta(&ureg, "J / rad");
            let joule = parse_delta(&ureg, "J");
            let policy = CompatPolicy::strict().allow(CompatRule::Pair(
                joule_per_rad.dimension().clone(),
                joule.dimension().clone(),
            ));
            let converter = joule_per_rad.converter_to_with(&joule, &policy).unwrap();
            assert_close(converter.apply(1.0), 1.0);
        }
    }

    mod panic_location {
        use super::*;
        use crate::test_utils::assert_panics_at_this_line;

        #[test]
        fn operators_panic_at_the_callers_line() {
            let (m, s) = units_from_two_registries();
            assert_panics_at_this_line!(&m * &s);
            assert_panics_at_this_line!(m.clone() * s.clone());
            assert_panics_at_this_line!(m.clone() * &s);
            assert_panics_at_this_line!(&m * s.clone());
            assert_panics_at_this_line!(&m / &s);
            assert_panics_at_this_line!(m.clone() / s.clone());
            assert_panics_at_this_line!(m.clone() / &s);
            assert_panics_at_this_line!(&m / s.clone());
        }

        #[test]
        fn methods_panic_at_the_callers_line() {
            let m = m_and_s().m;
            let huge = m.try_pow(Exp::int(i64::MAX)).unwrap();
            let tiny = m.try_pow(Exp::int(i64::MIN)).unwrap();
            assert_panics_at_this_line!(huge.pow(Exp::int(2)));
            assert_panics_at_this_line!(tiny.recip());
        }
    }

    mod properties {
        use super::*;
        use crate::test_utils::{build, exponent, factors, mks_registry};
        use proptest::prelude::*;

        proptest! {
            #[test]
            fn mul_commutes(a in factors(), b in factors()) {
                let ureg = mks_registry();
                let unit_a = build(&ureg, &a);
                let unit_b = build(&ureg, &b);
                let left = unit_a.try_mul(&unit_b).unwrap();
                let right = unit_b.try_mul(&unit_a).unwrap();
                prop_assert_eq!(left, right);
            }

            #[test]
            fn mul_associates(a in factors(), b in factors(), c in factors()) {
                let ureg = mks_registry();
                let unit_a = build(&ureg, &a);
                let unit_b = build(&ureg, &b);
                let unit_c = build(&ureg, &c);
                let left = unit_a.try_mul(&unit_b).unwrap().try_mul(&unit_c).unwrap();
                let right = unit_a.try_mul(&unit_b.try_mul(&unit_c).unwrap()).unwrap();
                prop_assert_eq!(left, right);
            }

            #[test]
            fn dimensionless_is_identity(a in factors()) {
                let ureg = mks_registry();
                let unit_a = build(&ureg, &a);
                let left = unit_a.try_mul(&DeltaUnit::dimensionless()).unwrap();
                prop_assert_eq!(left, unit_a);
            }

            #[test]
            fn recip_is_involution(a in factors()) {
                let ureg = mks_registry();
                let unit_a = build(&ureg, &a);
                let left = unit_a.try_recip().unwrap().try_recip().unwrap();
                prop_assert_eq!(left, unit_a);
            }

            #[test]
            fn mul_by_recip_is_dimensionless(a in factors()) {
                let ureg = mks_registry();
                let unit_a = build(&ureg, &a);
                let one = DeltaUnit::dimensionless();
                let left = unit_a.try_mul(&unit_a.try_recip().unwrap()).unwrap();
                prop_assert_eq!(left, one);
            }

            #[test]
            fn div_is_mul_by_recip(a in factors(), b in factors()) {
                let ureg = mks_registry();
                let unit_a = build(&ureg, &a);
                let unit_b = build(&ureg, &b);
                let left = unit_a.try_div(&unit_b).unwrap();
                let right = unit_a.try_mul(&unit_b.try_recip().unwrap()).unwrap();
                prop_assert_eq!(left, right);
            }

            #[test]
            fn pow_composes(a in factors(), m in exponent(), n in exponent()) {
                let ureg = mks_registry();
                let unit_a = build(&ureg, &a);
                let left = unit_a.try_pow(m).unwrap().try_pow(n).unwrap();
                let right = unit_a.try_pow(m.try_mul(n).unwrap()).unwrap();
                prop_assert_eq!(left, right);
            }

            #[test]
            fn pow_distributes_over_mul(a in factors(), b in factors(), n in exponent()) {
                let ureg = mks_registry();
                let unit_a = build(&ureg, &a);
                let unit_b = build(&ureg, &b);
                let left = unit_a.try_mul(&unit_b).unwrap().try_pow(n).unwrap();
                let right = unit_a.try_pow(n).unwrap().try_mul(&unit_b.try_pow(n).unwrap()).unwrap();
                prop_assert_eq!(left, right);
            }

            #[test]
            fn dimension_is_homomorphic(a in factors(), b in factors()) {
                let ureg = mks_registry();
                let unit_a = build(&ureg, &a);
                let unit_b = build(&ureg, &b);
                let unit_ab = unit_a.try_mul(&unit_b).unwrap();
                let dim_a = unit_a.dimension();
                let dim_b = unit_b.dimension();
                let left = unit_ab.dimension();
                let right = &dim_a.try_mul(dim_b).unwrap();
                prop_assert_eq!(left, right);
            }

            #[test]
            fn numerical_factor_is_homomorphic(a in factors(), b in factors()) {
                let ureg = mks_registry();
                let a = build(&ureg, &a);
                let b = build(&ureg, &b);
                let (factor_ab, _) = a.try_mul(&b).unwrap().to_base().unwrap();
                let (factor_a, _) = a.to_base().unwrap();
                let (factor_b, _) = b.to_base().unwrap();
                assert_factor_close(factor_ab, factor_a * factor_b);
            }
        }
    }
}
