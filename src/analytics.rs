use crate::curves::Curves;
use serde::Serialize;
use std::{error::Error, fmt};

const SHORT_MATURITY: u32 = 12;
const LONG_MATURITY: u32 = 60;
const CURVATURE_TARGET: u32 = 36;

type CurveInputs<'a> = (bool, &'a [u32], &'a [String], &'a [Vec<f64>]);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalyticsError {
    InvalidData(&'static str),
    DateNotFound(String),
    CurvatureUnavailable,
    NonFiniteShock,
    NonFiniteResult,
}

impl fmt::Display for AnalyticsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidData(message) => formatter.write_str(message),
            Self::DateNotFound(date) => write!(formatter, "Data não encontrada: {date}."),
            Self::CurvatureUnavailable => {
                formatter.write_str("A curva não possui vértice interno para choque de curvatura.")
            }
            Self::NonFiniteShock => formatter.write_str("Os choques devem ser números finitos."),
            Self::NonFiniteResult => {
                formatter.write_str("A análise gerou um resultado numérico não finito.")
            }
        }
    }
}

impl Error for AnalyticsError {}

#[derive(Clone, Serialize)]
pub struct AnalysisResponse {
    pub source: &'static str,
    pub demo: bool,
    pub maturities_months: Vec<u32>,
    pub series: Vec<AnalyticalSeries>,
}

#[derive(Clone, Serialize)]
pub struct AnalyticalSeries {
    pub date: String,
    pub level_pct: f64,
    pub slope_pct: f64,
    pub curvature_pct: Option<f64>,
    pub forwards: Vec<ForwardRate>,
}

#[derive(Clone, Serialize)]
pub struct ForwardRate {
    pub start_months: u32,
    pub end_months: u32,
    pub rate_pct: f64,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Factors {
    pub level_pct: f64,
    pub slope_pct: f64,
    pub curvature_pct: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
pub struct ScenarioShock {
    pub level_bp: f64,
    pub slope_bp: f64,
    pub curvature_bp: f64,
}

#[derive(Clone, Serialize)]
pub struct ScenarioResponse {
    pub source: &'static str,
    pub demo: bool,
    pub date: String,
    pub maturities_months: Vec<u32>,
    pub base_rates_pct: Vec<f64>,
    pub scenario_rates_pct: Vec<f64>,
    pub base_factors: Factors,
    pub scenario_factors: Factors,
    pub forwards: Vec<ForwardRate>,
}

pub fn analyze(curves: &Curves) -> Result<AnalysisResponse, AnalyticsError> {
    let (demo, maturities, dates, rates) = validate_inputs(curves)?;
    let anchors = Anchors::new(maturities)?;
    let series: Vec<_> = dates
        .iter()
        .zip(rates)
        .map(|(date, row)| {
            let factors = factors(row, maturities, anchors)?;
            Ok(AnalyticalSeries {
                date: date.clone(),
                level_pct: factors.level_pct,
                slope_pct: factors.slope_pct,
                curvature_pct: factors.curvature_pct,
                forwards: forwards(maturities, row)?,
            })
        })
        .collect::<Result<_, AnalyticsError>>()?;
    Ok(AnalysisResponse {
        source: if demo {
            "Simulação Nelson–Siegel"
        } else {
            "CSV fornecido localmente"
        },
        demo,
        maturities_months: maturities.to_vec(),
        series,
    })
}

pub fn scenario(
    curves: &Curves,
    date: &str,
    shock: ScenarioShock,
) -> Result<ScenarioResponse, AnalyticsError> {
    if ![shock.level_bp, shock.slope_bp, shock.curvature_bp]
        .iter()
        .all(|value| value.is_finite())
    {
        return Err(AnalyticsError::NonFiniteShock);
    }
    let (demo, maturities, dates, rates) = validate_inputs(curves)?;
    let anchors = Anchors::new(maturities)?;
    let index = dates
        .iter()
        .position(|candidate| candidate == date)
        .ok_or_else(|| AnalyticsError::DateNotFound(date.to_owned()))?;
    if anchors.inner.is_none() && shock.curvature_bp != 0.0 {
        return Err(AnalyticsError::CurvatureUnavailable);
    }
    let base_rates_pct = rates[index].to_vec();
    let scenario_rates_pct = base_rates_pct
        .iter()
        .zip(maturities)
        .map(|(rate, maturity)| {
            rate + shock.level_bp / 100.0
                + shock.slope_bp / 100.0 * anchors.slope_weight(*maturity)
                + shock.curvature_bp / 100.0 * anchors.curvature_weight(*maturity, maturities)
        })
        .collect::<Vec<_>>();
    if !scenario_rates_pct.iter().all(|value| value.is_finite()) {
        return Err(AnalyticsError::InvalidData(
            "A curva de cenário gerou taxas não finitas.",
        ));
    }
    let base_factors = factors(&rates[index], maturities, anchors)?;
    let scenario_factors = factors(&scenario_rates_pct, maturities, anchors)?;
    let forwards = forwards(maturities, &scenario_rates_pct)?;
    Ok(ScenarioResponse {
        source: if demo {
            "Simulação Nelson–Siegel"
        } else {
            "CSV fornecido localmente"
        },
        demo,
        date: date.to_owned(),
        maturities_months: maturities.to_vec(),
        base_rates_pct,
        scenario_rates_pct,
        base_factors,
        scenario_factors,
        forwards,
    })
}

#[derive(Clone, Copy)]
struct Anchors {
    short: usize,
    long: usize,
    inner: Option<usize>,
}

impl Anchors {
    fn new(maturities: &[u32]) -> Result<Self, AnalyticsError> {
        let short = maturities
            .iter()
            .position(|&maturity| maturity == SHORT_MATURITY)
            .ok_or(AnalyticsError::InvalidData(
                "A curva precisa do vértice de 12 meses.",
            ))?;
        let long = maturities
            .iter()
            .position(|&maturity| maturity == LONG_MATURITY)
            .ok_or(AnalyticsError::InvalidData(
                "A curva precisa do vértice de 60 meses.",
            ))?;
        let inner = maturities
            .iter()
            .enumerate()
            .filter(|(_, &maturity)| (SHORT_MATURITY..=LONG_MATURITY).contains(&maturity))
            .filter(|(_, &maturity)| maturity != SHORT_MATURITY && maturity != LONG_MATURITY)
            .min_by_key(|(_, &maturity)| (maturity.abs_diff(CURVATURE_TARGET), maturity))
            .map(|(index, _)| index);
        Ok(Self { short, long, inner })
    }

    fn slope_weight(self, maturity: u32) -> f64 {
        ((f64::from(maturity) - f64::from(SHORT_MATURITY))
            / f64::from(LONG_MATURITY - SHORT_MATURITY))
        .clamp(0.0, 1.0)
    }

    fn curvature_weight(self, maturity: u32, maturities: &[u32]) -> f64 {
        let Some(inner) = self.inner else {
            return 0.0;
        };
        let inner_maturity = f64::from(maturities[inner]);
        let maturity = f64::from(maturity);
        if !(f64::from(SHORT_MATURITY)..=f64::from(LONG_MATURITY)).contains(&maturity)
            || maturity == f64::from(SHORT_MATURITY)
            || maturity == f64::from(LONG_MATURITY)
        {
            return 0.0;
        }
        if maturity <= inner_maturity {
            (maturity - f64::from(SHORT_MATURITY)) / (inner_maturity - f64::from(SHORT_MATURITY))
        } else {
            (f64::from(LONG_MATURITY) - maturity) / (f64::from(LONG_MATURITY) - inner_maturity)
        }
    }
}

fn validate_inputs(curves: &Curves) -> Result<CurveInputs<'_>, AnalyticsError> {
    let (demo, maturities, dates, rates) = curves.model_inputs();
    if maturities.len() < 2 || dates.len() != rates.len() {
        return Err(AnalyticsError::InvalidData(
            "Dimensões inconsistentes da curva.",
        ));
    }
    if maturities.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(AnalyticsError::InvalidData(
            "Os prazos devem estar em ordem crescente.",
        ));
    }
    if rates
        .iter()
        .any(|row| row.len() != maturities.len() || row.iter().any(|value| !value.is_finite()))
    {
        return Err(AnalyticsError::InvalidData(
            "A matriz de taxas possui valores inválidos.",
        ));
    }
    Ok((demo, maturities, dates, rates))
}

fn factors(row: &[f64], maturities: &[u32], anchors: Anchors) -> Result<Factors, AnalyticsError> {
    let level_pct = row[anchors.short];
    let slope_pct = row[anchors.long] - level_pct;
    let curvature_pct = anchors.inner.map(|inner| {
        let short_maturity = f64::from(maturities[anchors.short]);
        let long_maturity = f64::from(maturities[anchors.long]);
        let inner_maturity = f64::from(maturities[inner]);
        let interpolated = level_pct
            + (row[anchors.long] - level_pct) * (inner_maturity - short_maturity)
                / (long_maturity - short_maturity);
        row[inner] - interpolated
    });
    let factors = Factors {
        level_pct,
        slope_pct,
        curvature_pct,
    };
    if !factors.level_pct.is_finite()
        || !factors.slope_pct.is_finite()
        || factors
            .curvature_pct
            .is_some_and(|value| !value.is_finite())
    {
        return Err(AnalyticsError::NonFiniteResult);
    }
    Ok(factors)
}

fn forwards(maturities: &[u32], rates: &[f64]) -> Result<Vec<ForwardRate>, AnalyticsError> {
    let forwards: Vec<_> = maturities
        .windows(2)
        .zip(rates.windows(2))
        .map(|(maturities, rates)| {
            let start_years = f64::from(maturities[0]) / 12.0;
            let end_years = f64::from(maturities[1]) / 12.0;
            ForwardRate {
                start_months: maturities[0],
                end_months: maturities[1],
                rate_pct: (rates[1] * end_years - rates[0] * start_years)
                    / (end_years - start_years),
            }
        })
        .collect();
    if forwards.iter().all(|forward| forward.rate_pct.is_finite()) {
        Ok(forwards)
    } else {
        Err(AnalyticsError::NonFiniteResult)
    }
}

#[cfg(test)]
mod tests {
    use super::{factors, AnalyticsError, Anchors};

    #[test]
    fn factors_reject_non_finite_derived_values() {
        let maturities = [12, 36, 60];
        let anchors = Anchors::new(&maturities).expect("anchors");
        let error = factors(&[-f64::MAX, 0.0, f64::MAX], &maturities, anchors)
            .expect_err("factor overflow must be rejected");

        assert_eq!(error, AnalyticsError::NonFiniteResult);
    }
}
