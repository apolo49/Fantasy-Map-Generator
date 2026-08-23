//! Coats-of-arms generation (JS `coa-generator.js` `generate`).
//!
//! Pure data: a [`Coa`] is a description (tinctures, division, ordinaries,
//! charges, shield shape) that the renderer turns into SVG. Tinctures stay
//! strings so patterns like `barry-argent-gules-small` survive verbatim.
//!
//! All probability branches follow the JS decision tree in order; the RNG
//! stream is the caller's, so COA generation participates in map
//! determinism.

use rand::rngs::StdRng;
// (rand::Rng is exercised through probability_utils helpers.)

use crate::modules::coa::tables::*;
use crate::utils::probability_utils::{chance, weighted_choice};

/// A heraldic charge instance.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CoaCharge {
    /// Charge name (JS `charge`).
    pub charge: String,
    /// Tincture or pattern string.
    pub t: String,
    /// Position grid key, e.g. `"e"`, `"jln"`, `"ABCDEFGHIKL"`.
    pub p: String,
    /// Size multiplier from `getSize`.
    pub size: f64,
    /// Counterchanged/divided field flag (`"counter" | "field" | "division"`).
    pub divided: Option<String>,
    /// Mirrored horizontally (2% roll when chargeData allows).
    pub sinister: bool,
    /// Flipped vertically (2% roll when chargeData allows).
    pub reversed: bool,
}

/// An ordinary (pale, fess, bordure, canton…).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CoaOrdinary {
    /// Ordinary name.
    pub ordinary: String,
    /// Tincture.
    pub t: String,
    /// Line pattern when drawn with one.
    pub line: Option<String>,
    /// Division interplay for ordinaries over divisions.
    pub divided: Option<String>,
}

/// A field division (per pale, per fess…) with its own tincture/line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CoaDivision {
    /// Division variant name.
    pub division: String,
    /// Tincture of the secondary field.
    pub t: String,
    /// Line pattern along the division cut.
    pub line: Option<String>,
}

/// A complete coat of arms description.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Coa {
    /// Field tincture or pattern (`t1`); patterns contain `-` separators.
    pub t1: String,
    /// Optional field division.
    pub division: Option<CoaDivision>,
    /// Ordinaries laid on the field.
    pub ordinaries: Vec<CoaOrdinary>,
    /// Charges (usually exactly one; divisions may add more).
    pub charges: Vec<CoaCharge>,
    /// Shield outline key drawn from [`SHIELDS`].
    pub shield: String,
}

/// Weighted draw helper returning the owned key.
fn rw<'a>(rng: &mut StdRng, pool: &'a [(&'static str, u32)]) -> &'a str {
    weighted_choice(rng, pool)
        .copied()
        .unwrap_or_else(|| pool.first().map_or("", |(k, _)| *k))
}

/// Weighted draw from a named group inside [`CHARGE_GROUPS`].
fn rw_charge_group(rng: &mut StdRng, group: &str) -> &'static str {
    CHARGE_GROUPS
        .iter()
        .find(|(name, _)| *name == group)
        .map(|(_, pool)| rw(rng, pool))
        .unwrap_or("roundel")
}

pub(crate) const EMPTY_POOL: &[(&str, u32)] = &[];

fn is_metal(t: &str) -> bool {
    let base = t.split('-').next_back().unwrap_or(t);
    TINCTURES
        .iter()
        .any(|(cat, items)| *cat == "metals" && items.iter().any(|(name, _)| **name == *base))
}

/// Heraldry category of a tincture (metals/colours/stains) for RoT.
fn tincture_type(t: &str) -> &'static str {
    let base = t.split('-').next_back().unwrap_or(t);
    for cat in ["metals", "colours", "stains"] {
        if TINCTURES
            .iter()
            .find(|(name, _)| *name == cat)
            .is_some_and(|(_, items)| items.iter().any(|(n, _)| **n == *base))
        {
            return cat;
        }
    }
    "pattern"
}

/// Internal generator state (JS closure variables).
struct Generator<'a> {
    rng: &'a mut StdRng,
    used_tinctures: Vec<String>,
    used_pattern: bool,
}

impl<'a> Generator<'a> {
    fn new(rng: &'a mut StdRng) -> Self {
        Self {
            rng,
            used_tinctures: Vec::new(),
            used_pattern: false,
        }
    }

    /// JS `getTincture`: category roll honouring Rule of Tincture.
    #[allow(clippy::too_many_arguments)]
    fn get_tincture(
        &mut self,
        element: &str,
        fields: &[String],
        rule_of_tincture: Option<&str>,
    ) -> String {
        let base = rule_of_tincture.and_then(|r| r.split('-').next_back().map(str::to_string));

        // Category selection weights differ per element.
        let categories = TINCTURES
            .iter()
            .find(|(name, _)| *name == element)
            .map(|(_, pool)| *pool)
            .unwrap_or(&[]);
        let mut category = rw(self.rng, categories);
        if rule_of_tincture.is_some() && category != "patterns" {
            category = if is_metal(base.as_deref().unwrap_or("")) {
                "colours"
            } else {
                "metals"
            };
        }
        if category == "metals"
            && fields.iter().any(|f| f == "or")
            && fields.iter().any(|f| f == "argent")
        {
            category = "colours";
        }
        let items = TINCTURES
            .iter()
            .find(|(name, _)| *name == category)
            .map(|(_, pool)| *pool)
            .unwrap_or(&[]);

        let mut tincture = rw(self.rng, items).to_string();
        while Some(tincture.as_str()) == base.as_deref() || fields.iter().any(|f| f == &tincture) {
            tincture = rw(self.rng, items).to_string();
        }

        if category != "patterns" && element != "charge" {
            self.used_tinctures.push(tincture.clone());
        }
        if category == "patterns" {
            self.used_pattern = true;
            tincture = self.define_pattern(&tincture, element);
        }
        tincture
    }

    /// JS `replaceTincture`: swap for another of the same category.
    fn replace_tincture(&mut self, t: &str) -> String {
        let cat = tincture_type(t);
        let items = TINCTURES
            .iter()
            .find(|(name, _)| *name == cat)
            .map(|(_, pool)| *pool)
            .unwrap_or(EMPTY_POOL);
        let mut next = rw(self.rng, items).to_string();
        while next == t {
            next = rw(self.rng, items).to_string();
        }
        next
    }

    /// JS `selectCharge`.
    fn select_charge(&mut self, set: Option<&[(&'static str, u32)]>) -> String {
        let group = match set {
            Some(pool) => rw(self.rng, pool),
            None => rw(self.rng, CHARGES_TYPES),
        };
        if group == "inescutcheon" {
            return "inescutcheon".to_string();
        }
        rw_charge_group(self.rng, group).to_string()
    }

    /// JS `definePattern`: append tincture pair (+size suffix).
    fn define_pattern(&mut self, pattern: &str, element: &str) -> String {
        let size = if chance(0.1, self.rng) {
            "-small"
        } else if chance(0.1, self.rng) {
            "-smaller"
        } else if chance(0.01, self.rng) {
            "-big"
        } else if chance(0.005, self.rng) {
            "-smallest"
        } else {
            ""
        };

        let mut t1: Option<&str> = None;
        let mut t2: Option<&str> = None;
        if chance(0.5, self.rng) && matches!(pattern, "vair" | "vairInPale" | "vairEnPointe") {
            t1 = Some("azure");
            t2 = Some("argent");
        } else if chance(0.8, self.rng) && pattern == "ermine" {
            t1 = Some("argent");
            t2 = Some("sable");
        } else if pattern == "pappellony" {
            if chance(0.2, self.rng) {
                t1 = Some("gules");
                t2 = Some("or");
            } else if chance(0.2, self.rng) {
                t1 = Some("argent");
                t2 = Some("sable");
            } else if chance(0.2, self.rng) {
                t1 = Some("azure");
                t2 = Some("argent");
            }
        } else if pattern == "masoned" {
            if chance(0.3, self.rng) {
                t1 = Some("gules");
                t2 = Some("argent");
            } else if chance(0.3, self.rng) {
                t1 = Some("argent");
                t2 = Some("sable");
            } else if chance(0.1, self.rng) {
                t1 = Some("or");
                t2 = Some("sable");
            }
        } else if pattern == "fretty" {
            if t2 == Some("sable") || chance(0.35, self.rng) {
                t1 = Some("argent");
                t2 = Some("gules");
            } else if chance(0.25, self.rng) {
                t1 = Some("sable");
                t2 = Some("or");
            } else if chance(0.15, self.rng) {
                t1 = Some("gules");
                t2 = Some("argent");
            }
        }

        let (t1, t2) = match (t1, t2) {
            (Some(a), Some(b)) => (a.to_string(), b.to_string()),
            _ => {
                let metal_first = chance(0.7, self.rng);
                let metals = TINCTURES
                    .iter()
                    .find(|(n, _)| *n == "metals")
                    .map(|(_, p)| *p)
                    .unwrap_or(EMPTY_POOL);
                let colours = TINCTURES
                    .iter()
                    .find(|(n, _)| *n == "colours")
                    .map(|(_, p)| *p)
                    .unwrap_or(EMPTY_POOL);
                if metal_first {
                    (
                        rw(self.rng, metals).to_string(),
                        rw(self.rng, colours).to_string(),
                    )
                } else {
                    (
                        rw(self.rng, colours).to_string(),
                        rw(self.rng, metals).to_string(),
                    )
                }
            }
        };

        let mut t1 = t1;
        let mut t2 = t2;
        if element == "division" {
            if self.used_tinctures.contains(&t1) {
                t1 = self.replace_tincture(&t1);
            }
            if self.used_tinctures.contains(&t2) {
                t2 = self.replace_tincture(&t2);
            }
        }
        self.used_tinctures.push(t1.clone());
        self.used_tinctures.push(t2.clone());

        if pattern == "semy" {
            return format!(
                "semy_of_{}-{t1}-{t2}{size}",
                self.select_charge(Some(CHARGES_SEMY))
            );
        }
        format!("{pattern}-{t1}-{t2}{size}")
    }

    /// JS `getSize`: charge scale by position occupancy.
    fn get_size(p: &str, ordinary: Option<&str>, division: Option<&str>) -> f64 {
        if p == "e" && matches!(ordinary, Some("bordure") | Some("orle")) {
            return 1.1;
        }
        if p == "e" {
            return 1.5;
        }
        if p == "jln" || p == "jlh" {
            return 0.7;
        }
        if matches!(p, "abcpqh" | "ez" | "be") {
            return 0.5;
        }
        if matches!(
            p,
            "a" | "b" | "c" | "d" | "f" | "g" | "h" | "i" | "bh" | "df"
        ) {
            return 0.5;
        }
        if matches!(p, "j" | "l" | "m" | "o" | "jlmo") && division == Some("perCross") {
            return 0.6;
        }
        match p.chars().count() {
            n if n > 10 => 0.18,
            n if n > 7 => 0.3,
            n if n > 4 => 0.4,
            n if n > 2 => 0.5,
            _ => 0.7,
        }
    }

    /// Mutate a charge with computed size, deduped position, orientation rolls.
    fn define_charge_attributes(
        &mut self,
        ordinary: Option<&str>,
        division: Option<&str>,
        charge: &mut CoaCharge,
    ) {
        charge.size *= Self::get_size(&charge.p, ordinary, division);

        // Deduplicate position letters preserving first-seen order.
        let mut seen = String::new();
        for c in charge.p.chars() {
            if !seen.contains(c) {
                seen.push(c);
            }
        }
        charge.p = seen;

        let data = CHARGE_DATA.iter().find(|d| d.name == charge.charge);
        if chance(0.02, self.rng) && data.is_some_and(|d| d.sinister) {
            charge.sinister = true;
        }
        if chance(0.02, self.rng) && data.is_some_and(|d| d.reversed) {
            charge.reversed = true;
        }
    }
}

/// Generate a coat of arms.
///
/// # Arguments
///
/// * `parent` - Inherited arms (state for provinces/burgs, province for
///   burgs); `None` for fresh generation
/// * `kinship` - Probability of inheriting each parent element (0–1)
/// * `dominion` - Probability of adding the parent canton (colonies)
/// * `burg_type` - Burg/state type steering themed charges; `"Generic"`
///   skips them
#[allow(clippy::too_many_lines)]
#[allow(unused_assignments)] // JS ladder reassigns p/t across branches
pub fn generate_coa(
    parent: Option<&Coa>,
    kinship: f64,
    dominion: f64,
    burg_type: &str,
    shield_override: Option<&str>,
    rng: &mut StdRng,
) -> Coa {
    let parent = parent.filter(|p| !p.t1.is_empty());
    let mut arms_gen = Generator::new(rng);

    // -- Field --
    let inherited_field = parent
        .filter(|_| chance(kinship, arms_gen.rng))
        .map(|p| p.t1.clone());
    let t1 = match inherited_field {
        Some(t) => t,
        None => arms_gen.get_tincture("field", &[], None),
    };
    if t1.contains('-') {
        arms_gen.used_pattern = true;
    }
    let mut coa = Coa {
        t1: t1.clone(),
        ..Default::default()
    };

    // -- Ordinary vs charge balance --
    let add_charge = chance(if arms_gen.used_pattern { 0.5 } else { 0.93 }, arms_gen.rng);
    let lined_ordinary = if (add_charge && chance(0.3, arms_gen.rng)) || chance(0.5, arms_gen.rng) {
        match parent {
            Some(p) if !p.ordinaries.is_empty() && chance(kinship, arms_gen.rng) => {
                Some(p.ordinaries[0].ordinary.clone())
            }
            _ => Some(rw(arms_gen.rng, ORDINARIES_LINED).to_string()),
        }
    } else {
        None
    };
    let ordinary = if (!add_charge && chance(0.65, arms_gen.rng)) || chance(0.3, arms_gen.rng) {
        lined_ordinary
            .clone()
            .or_else(|| Some(rw(arms_gen.rng, ORDINARIES_STRAIGHT).to_string()))
    } else {
        None
    };

    let rare_divided = matches!(
        ordinary.as_deref(),
        Some("chief") | Some("terrace") | Some("chevron") | Some("quarter") | Some("flaunches")
    );

    // -- Division ladder --
    let divisioned = if rare_divided || (add_charge && ordinary.is_some()) {
        chance(0.03, arms_gen.rng)
    } else if add_charge {
        chance(0.3, arms_gen.rng)
    } else if ordinary.is_some() {
        chance(0.7, arms_gen.rng)
    } else {
        chance(0.995, arms_gen.rng)
    };

    let division = if divisioned {
        match parent {
            Some(p) if p.division.is_some() && chance((kinship - 0.1).max(0.0), arms_gen.rng) => {
                p.division.as_ref().map(|d| d.division.clone())
            }
            _ => Some(rw(arms_gen.rng, DIVISION_VARIANTS).to_string()),
        }
    } else {
        None
    };

    if let Some(division_name) = &division {
        let field_snapshot = arms_gen.used_tinctures.clone();
        let prefer_field = chance(0.98, arms_gen.rng);
        let t = arms_gen.get_tincture(
            "division",
            &field_snapshot,
            if prefer_field {
                Some(coa.t1.as_str())
            } else {
                None
            },
        );
        let lines_for_division = DIVISION_LINES
            .iter()
            .find(|(name, _)| *name == division_name);
        coa.division = Some(CoaDivision {
            division: division_name.clone(),
            t,
            line: if arms_gen.used_pattern || (ordinary.is_some() && chance(0.7, arms_gen.rng)) {
                Some("straight".to_string())
            } else {
                lines_for_division.map(|(_, pool)| rw(arms_gen.rng, pool).to_string())
            },
        });
    }

    if let Some(ordinary_name) = &ordinary {
        let t = arms_gen.get_tincture("charge", &[], Some(coa.t1.as_str()));
        let line = if lined_ordinary.is_some() {
            Some(
                if arms_gen.used_pattern || (division.is_some() && chance(0.7, arms_gen.rng)) {
                    "straight".to_string()
                } else {
                    rw(arms_gen.rng, LINES).to_string()
                },
            )
        } else {
            None
        };
        let divided = if division.is_some()
            && !add_charge
            && !arms_gen.used_pattern
            && chance(0.5, arms_gen.rng)
            && !matches!(ordinary_name.as_str(), "bordure" | "orle")
        {
            if chance(0.8, arms_gen.rng) {
                Some("counter".to_string())
            } else if chance(0.6, arms_gen.rng) {
                Some("field".to_string())
            } else {
                Some("division".to_string())
            }
        } else {
            None
        };
        coa.ordinaries.push(CoaOrdinary {
            ordinary: ordinary_name.clone(),
            t,
            line,
            divided,
        });
    }

    // -- Charge --
    if add_charge {
        let parent_charge = parent
            .filter(|p| !p.charges.is_empty())
            .filter(|_| chance((kinship - 0.1).max(0.0), arms_gen.rng));
        let charge = if let Some(p) = &parent_charge {
            p.charges[0].charge.clone()
        } else if burg_type != "Generic" && chance(0.3, arms_gen.rng) {
            TYPE_MAPPING
                .iter()
                .find(|(name, _)| *name == burg_type)
                .map(|(_, pool)| rw(arms_gen.rng, pool))
                .unwrap_or("roundel")
                .to_string()
        } else if ordinary.is_some() || divisioned {
            arms_gen.select_charge(Some(CHARGES_TYPES))
        } else {
            arms_gen.select_charge(Some(CHARGES_SINGLE))
        };
        let data = CHARGE_DATA.iter().find(|d| d.name == charge);
        let (mut p, mut t): (String, String) = (String::new(), String::new());

        let ordinary_data_positions_on = ordinary.as_deref().and_then(|o| {
            ORDINARIES_DATA
                .iter()
                .find(|(name, _)| *name == o)
                .and_then(|(_, entries)| {
                    entries
                        .iter()
                        .find(|(k, _)| *k == "positionsOn")
                        .map(|(_, v)| *v)
                })
        });
        let ordinary_data_positions_off = ordinary.as_deref().and_then(|o| {
            ORDINARIES_DATA
                .iter()
                .find(|(name, _)| *name == o)
                .and_then(|(_, entries)| {
                    entries
                        .iter()
                        .find(|(k, _)| *k == "positionsOff")
                        .map(|(_, v)| *v)
                })
        });

        if let (Some(pool), true) = (ordinary_data_positions_on, chance(0.8, arms_gen.rng)) {
            p = rw(arms_gen.rng, pool).to_string();
            t = if !arms_gen.used_pattern && chance(0.3, arms_gen.rng) {
                coa.t1.clone()
            } else {
                let rot = coa.ordinaries.first().map(|o| o.t.as_str());
                arms_gen.get_tincture("charge", &[], rot)
            };
        } else if let (Some(pool), true) = (ordinary_data_positions_off, chance(0.95, arms_gen.rng))
        {
            p = rw(arms_gen.rng, pool).to_string();
            t = if !arms_gen.used_pattern && chance(0.3, arms_gen.rng) {
                coa.ordinaries
                    .first()
                    .map_or_else(|| "gules".to_string(), |o| o.t.clone())
            } else {
                arms_gen.get_tincture(
                    "charge",
                    &arms_gen.used_tinctures.clone(),
                    Some(coa.t1.as_str()),
                )
            };
        } else if let Some(pool) = division
            .as_deref()
            .and_then(|d| POSITIONS_DIVISIONS.iter().find(|(name, _)| *name == d))
            .map(|(_, v)| v)
        {
            p = rw(arms_gen.rng, pool).to_string();
            let mut fields = arms_gen.used_tinctures.clone();
            if let Some(o) = coa.ordinaries.first() {
                fields.push(o.t.clone());
            }
            t = arms_gen.get_tincture("charge", &fields, Some(coa.t1.as_str()));
        } else if let Some(pool) = data.and_then(|d| d.positions) {
            p = rw(arms_gen.rng, pool).to_string();
            t = arms_gen.get_tincture(
                "charge",
                &arms_gen.used_tinctures.clone(),
                Some(coa.t1.as_str()),
            );
        } else {
            p = if arms_gen.used_pattern {
                "e".to_string()
            } else if POSITION_CONVENTIONAL_SET.contains(&charge.as_str()) {
                rw(arms_gen.rng, POSITIONS_CONVENTIONAL).to_string()
            } else {
                rw(arms_gen.rng, POSITIONS_COMPLEX).to_string()
            };
            let mut fields = arms_gen.used_tinctures.clone();
            if let Some(o) = coa.ordinaries.first() {
                fields.push(o.t.clone());
            }
            t = arms_gen.get_tincture("charge", &fields, Some(coa.t1.as_str()));
        }

        // Natural tincture override.
        if let Some(natural) = data.and_then(|d| d.natural)
            && natural != t
            && coa.ordinaries.first().is_none_or(|o| o.t != natural)
        {
            t = natural.to_string();
        }

        coa.charges.push(CoaCharge {
            charge: charge.clone(),
            t,
            p,
            size: 1.0,
            divided: None,
            sinister: false,
            reversed: false,
        });

        let colors = data.map_or(1, |d| d.colors);
        if colors > 1 {
            let t2 = if chance(0.25, arms_gen.rng) {
                arms_gen.get_tincture(
                    "charge",
                    &arms_gen.used_tinctures.clone(),
                    Some(coa.t1.as_str()),
                )
            } else {
                coa.charges[0].t.clone()
            };
            coa.charges[0].t = t2; // JS keeps item.t as primary; t2 folds into t
        }
        if colors > 2 {
            let t3 = if chance(0.5, arms_gen.rng) {
                arms_gen.get_tincture(
                    "charge",
                    &arms_gen.used_tinctures.clone(),
                    Some(coa.t1.as_str()),
                )
            } else {
                coa.charges[0].t.clone()
            };
            coa.charges[0].t = t3;
        }

        // Bordure ring gains a central companion charge.
        if coa.charges[0].p == "ABCDEFGHIKL" && chance(0.95, arms_gen.rng) {
            coa.charges[0].charge = rw_charge_group(arms_gen.rng, "conventional").to_string();
            let central = arms_gen.select_charge(Some(CHARGES_SINGLE));
            let ct = arms_gen.get_tincture(
                "charge",
                &arms_gen.used_tinctures.clone(),
                Some(coa.t1.as_str()),
            );
            coa.charges.push(CoaCharge {
                charge: central,
                t: ct,
                p: "e".into(),
                size: 1.0,
                divided: None,
                sinister: false,
                reversed: false,
            });
        } else if chance(0.8, arms_gen.rng) && charge == "inescutcheon" {
            let inner = arms_gen.select_charge(Some(CHARGES_TYPES));
            let it = arms_gen.get_tincture("charge", &[], Some(coa.charges[0].t.as_str()));
            coa.charges.push(CoaCharge {
                charge: inner,
                t: it,
                p: coa.charges[0].p.clone(),
                size: 0.5,
                divided: None,
                sinister: false,
                reversed: false,
            });
        } else if division.is_some() && ordinary.is_none() {
            let allow_counter = !arms_gen.used_pattern
                && coa
                    .division
                    .as_ref()
                    .and_then(|d| d.line.as_deref())
                    .is_none_or(|l| l == "straight");

            if chance(0.3, arms_gen.rng)
                && matches!(division.as_deref(), Some("perPale") | Some("perFess"))
                && coa.division.as_ref().and_then(|d| d.line.as_deref()) == Some("straight")
            {
                coa.charges[0].divided = Some("field".to_string());
                if chance(0.95, arms_gen.rng) {
                    let p2 = if coa.charges[0].p == "e" || chance(0.5, arms_gen.rng) {
                        "e".to_string()
                    } else {
                        division_pool(arms_gen.rng, division.as_deref().unwrap_or(""))
                    };
                    let dt = coa
                        .division
                        .as_ref()
                        .map_or("gules", |d| d.t.as_str())
                        .to_string();
                    let c2 = arms_gen.select_charge(Some(CHARGES_SINGLE));
                    coa.charges.push(CoaCharge {
                        charge: c2,
                        t: dt,
                        p: p2,
                        size: 1.0,
                        divided: Some("division".into()),
                        sinister: false,
                        reversed: false,
                    });
                }
            } else if allow_counter && chance(0.4, arms_gen.rng) {
                coa.charges[0].divided = Some("counter".to_string());
            } else if matches!(
                division.as_deref(),
                Some("perPale") | Some("perFess") | Some("perBend") | Some("perBendSinister")
            ) && chance(0.8, arms_gen.rng)
            {
                let (p1, p2) = match division.as_deref() {
                    Some("perPale") => ("p", "q"),
                    Some("perFess") => ("k", "n"),
                    Some("perBend") => ("l", "m"),
                    _ => ("j", "o"),
                };
                coa.charges[0].p = p1.to_string();
                let dt = coa
                    .division
                    .as_ref()
                    .map_or("gules", |d| d.t.as_str())
                    .to_string();
                let c2 = arms_gen.select_charge(Some(CHARGES_SINGLE));
                coa.charges.push(CoaCharge {
                    charge: c2,
                    t: dt,
                    p: p2.to_string(),
                    size: 1.0,
                    divided: None,
                    sinister: false,
                    reversed: false,
                });
            } else if matches!(division.as_deref(), Some("perCross") | Some("perSaltire"))
                && chance(0.5, arms_gen.rng)
            {
                let quad: [(&str, &str); 4] = if division.as_deref() == Some("perCross") {
                    [("j", "l"), ("m", "o"), ("", ""), ("", "")]
                } else {
                    [("b", "d"), ("f", "h"), ("", ""), ("", "")]
                };
                coa.charges[0].p = quad[0].0.to_string();
                let spots = [quad[0].1, quad[1].0, quad[1].1];
                let dt = coa
                    .division
                    .as_ref()
                    .map_or("gules", |d| d.t.as_str())
                    .to_string();
                for (i, spot) in spots.iter().enumerate() {
                    if spot.is_empty() {
                        continue;
                    }
                    let c = arms_gen.select_charge(Some(CHARGES_SINGLE));
                    let ct = if i == 0 { dt.clone() } else { coa.t1.clone() };
                    coa.charges.push(CoaCharge {
                        charge: c,
                        t: ct,
                        p: (*spot).to_string(),
                        size: 1.0,
                        divided: None,
                        sinister: false,
                        reversed: false,
                    });
                }
            } else if allow_counter && coa.charges[0].p.chars().count() > 1 {
                coa.charges[0].divided = Some("counter".to_string());
            }
        }

        let ordinary_ref = ordinary.clone();
        let division_ref = division.clone();
        for i in 0..coa.charges.len() {
            let ch = &mut coa.charges[i];
            arms_gen.define_charge_attributes(ordinary_ref.as_deref(), division_ref.as_deref(), ch);
        }
    }

    // -- Dominion canton carrying the parent's main charge --
    if dominion > 0.0
        && chance(dominion, arms_gen.rng)
        && parent.is_some_and(|p| !p.charges.is_empty())
    {
        let parent_arms = parent.unwrap();
        let invert = tincture_type(&parent_arms.t1) == tincture_type(&coa.t1);
        let canton_t = if invert {
            arms_gen.get_tincture(
                "division",
                &arms_gen.used_tinctures.clone(),
                Some(coa.t1.as_str()),
            )
        } else {
            parent_arms.t1.clone()
        };

        for charge in &mut coa.charges {
            if charge.size >= 1.4 && charge.size < 1.5 {
                charge.size = 1.4;
            }
            charge.p.retain(|c| !matches!(c, 'a' | 'j' | 'y'));
        }
        coa.charges.retain(|c| !c.p.is_empty());

        let mut carried = parent_arms.charges[0].charge.clone();
        if carried == "inescutcheon" && parent_arms.charges.len() > 1 {
            carried = parent_arms.charges[1].charge.clone();
        }
        let mut t2 = if invert {
            parent_arms.t1.clone()
        } else {
            parent_arms.charges[0].t.clone()
        };
        if tincture_type(&canton_t) == tincture_type(&t2) {
            t2 = arms_gen.get_tincture(
                "charge",
                &arms_gen.used_tinctures.clone(),
                Some(canton_t.as_str()),
            );
        }
        coa.charges.push(CoaCharge {
            charge: carried,
            t: t2,
            p: "y".into(),
            size: 0.5,
            divided: None,
            sinister: false,
            reversed: false,
        });
        coa.ordinaries.push(CoaOrdinary {
            ordinary: "canton".into(),
            t: canton_t,
            line: None,
            divided: None,
        });
    }

    // -- Shield shape --
    coa.shield = match shield_override {
        Some(s) => s.to_string(),
        None => {
            let group = rw(
                arms_gen.rng,
                SHIELDS
                    .iter()
                    .find(|(n, _)| *n == "types")
                    .map(|(_, p)| *p)
                    .unwrap_or(EMPTY_POOL),
            );
            SHIELDS
                .iter()
                .find(|(name, _)| *name == group)
                .map(|(_, pool)| rw(arms_gen.rng, pool))
                .unwrap_or("heater")
                .to_string()
        }
    };

    coa
}

/// Conventional charges use the conventional placement table.
static POSITION_CONVENTIONAL_SET: &[&str] = CONVENTIONAL_CHARGE_NAMES;

fn division_pool(rng: &mut StdRng, division: &str) -> String {
    POSITIONS_DIVISIONS
        .iter()
        .find(|(name, _)| *name == division)
        .map(|(_, pool)| rw(rng, pool).to_string())
        .unwrap_or_else(|| "e".to_string())
}

/// Conventional charge names (keys of the conventional group).
const CONVENTIONAL_CHARGE_NAMES: &[&str] = &[
    "annulet",
    "billet",
    "carreau",
    "comet",
    "compassRose",
    "crescent",
    "estoile",
    "fleurDeLis",
    "fountain",
    "fusil",
    "gear",
    "goutte",
    "heart",
    "lozenge",
    "lozengeFaceted",
    "lozengePloye",
    "mascle",
    "moonInCrescent",
    "mullet",
    "mullet10",
    "mullet4",
    "mullet6",
    "mullet6Faceted",
    "mullet6Pierced",
    "mullet7",
    "mullet8",
    "mulletFaceted",
    "mulletPierced",
    "pique",
    "roundel",
    "roundel2",
    "rustre",
    "spiral",
    "sun",
    "sunInSplendour",
    "sunInSplendour2",
    "trefle",
];

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    #[test]
    fn fresh_generation_produces_valid_structure() {
        let mut rng = StdRng::seed_from_u64(42);
        for _ in 0..50 {
            let coa = generate_coa(None, 0.25, 0.0, "Generic", None, &mut rng);
            assert!(!coa.t1.is_empty());
            assert!(!coa.shield.is_empty());
            for charge in &coa.charges {
                assert!(charge.size > 0.0);
                assert!(!charge.p.is_empty());
                assert!(!charge.t.is_empty());
            }
        }
    }

    #[test]
    fn generation_is_deterministic_per_seed() {
        let build = || {
            let mut rng = StdRng::seed_from_u64(7);
            generate_coa(None, 0.4, 0.5, "Naval", None, &mut rng)
        };
        assert_eq!(build(), build());
    }

    #[test]
    fn kinship_one_inherits_parent_field() {
        let parent = Coa {
            t1: "azure".into(),
            ..Default::default()
        };
        let mut rng = StdRng::seed_from_u64(3);
        // P(kinship=1) always inherits the field.
        for _ in 0..10 {
            let coa = generate_coa(Some(&parent), 1.0, 0.0, "Generic", Some("heater"), &mut rng);
            assert_eq!(coa.t1, "azure");
            assert_eq!(coa.shield, "heater");
        }
    }
}
