use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, error::Error, io, path::Path};

#[derive(Clone, Serialize)]
pub struct Curves {
    source: &'static str,
    demo: bool,
    maturities_months: Vec<u32>,
    dates: Vec<String>,
    rates_pct: Vec<Vec<f64>>,
}

#[derive(Deserialize)]
struct Observation {
    date: NaiveDate,
    maturity_months: u32,
    rate_pct: f64,
}

impl Curves {
    pub fn demo() -> Self {
        let maturities_months = vec![3, 6, 9, 12, 18, 24, 36, 48, 60, 72, 84, 96, 108, 120];
        let mut dates = Vec::new();
        let mut rates_pct = Vec::new();
        for month in 0..36 {
            dates.push(format!("{}-{:02}-01", 2023 + month / 12, month % 12 + 1));
            let t = f64::from(month);
            let level = 11.5 + 1.2 * (t / 8.0).sin() + 0.065 * t;
            let slope = -2.1 + 3.3 * (t / 7.2 + 0.75).cos();
            let curvature = 4.0 * (t / 8.0 - 0.35).sin();
            rates_pct.push(
                maturities_months
                    .iter()
                    .map(|&maturity| {
                        let x = f64::from(maturity) / 24.0;
                        let loading = -(-x).exp_m1() / x;
                        level + slope * loading + curvature * (loading - (-x).exp())
                    })
                    .collect(),
            );
        }
        Self {
            source: "Simulação Nelson–Siegel",
            demo: true,
            maturities_months,
            dates,
            rates_pct,
        }
    }

    pub fn from_csv(path: impl AsRef<Path>) -> Result<Self, Box<dyn Error>> {
        let mut reader = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .from_path(path)?;
        let mut by_date = BTreeMap::<NaiveDate, BTreeMap<u32, f64>>::new();
        for row in reader.deserialize() {
            let Observation {
                date,
                maturity_months,
                rate_pct,
            } = row?;
            if maturity_months == 0 || !rate_pct.is_finite() {
                return Err(invalid(
                    "Prazos devem ser positivos e as taxas devem ser finitas.",
                ));
            }
            if by_date
                .entry(date)
                .or_default()
                .insert(maturity_months, rate_pct)
                .is_some()
            {
                return Err(invalid(format!(
                    "Observação duplicada em {date}, prazo {maturity_months} meses."
                )));
            }
        }
        let Some(reference) = by_date.values().next() else {
            return Err(invalid("CSV vazio."));
        };
        let maturities_months: Vec<_> = reference.keys().copied().collect();
        if by_date.len() < 2
            || ![12, 60]
                .iter()
                .all(|maturity| reference.contains_key(maturity))
        {
            return Err(invalid(
                "Informe ao menos duas datas e inclua os prazos de 12 e 60 meses.",
            ));
        }
        let mut dates = Vec::new();
        let mut rates_pct = Vec::new();
        for (date, observations) in by_date {
            if !observations
                .keys()
                .copied()
                .eq(maturities_months.iter().copied())
            {
                return Err(invalid(format!(
                    "A grade de prazos em {date} difere da primeira data."
                )));
            }
            dates.push(date.to_string());
            rates_pct.push(observations.into_values().collect());
        }
        Ok(Self {
            source: "CSV fornecido localmente",
            demo: false,
            maturities_months,
            dates,
            rates_pct,
        })
    }
}

fn invalid(message: impl Into<String>) -> Box<dyn Error> {
    io::Error::new(io::ErrorKind::InvalidData, message.into()).into()
}

impl Curves {
    pub(crate) fn model_inputs(&self) -> (bool, &[u32], &[String], &[Vec<f64>]) {
        (
            self.demo,
            &self.maturities_months,
            &self.dates,
            &self.rates_pct,
        )
    }
}
