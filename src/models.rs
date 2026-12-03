use crate::curves::Curves;
use chrono::{Datelike, NaiveDate};
use nalgebra::{Matrix2, Matrix3, SMatrix, Vector2, Vector3};
use rand::{rngs::StdRng, SeedableRng};
use rand_distr::{ChiSquared, Distribution, Gamma, StandardNormal};
use serde::Serialize;
use std::collections::BTreeMap;

type Coefficients = SMatrix<f64, 3, 2>;
const DRAWS: usize = 2_000;
const HORIZON: usize = 6;

#[derive(Serialize)]
pub struct Interval {
    pub median: f64,
    pub lower: f64,
    pub upper: f64,
}

#[derive(Serialize)]
pub struct Results {
    demo: bool,
    maturities: Vec<u32>,
    months: Vec<String>,
    levels: Vec<[f64; 2]>,
    bvar: Vec<[Interval; 2]>,
    hierarchical: Vec<HierarchicalEstimate>,
    tvp: Vec<TimeVaryingEstimate>,
}

#[derive(Serialize)]
struct HierarchicalEstimate {
    raw: f64,
    pooled: Interval,
}

#[derive(Serialize)]
struct TimeVaryingEstimate {
    month: String,
    short_to_long: Interval,
    long_to_short: Interval,
}

fn interval(mut draws: Vec<f64>) -> Interval {
    draws.sort_unstable_by(f64::total_cmp);
    let quantile = |p: f64| draws[((draws.len() - 1) as f64 * p).round() as usize];
    Interval {
        median: quantile(0.5),
        lower: quantile(0.05),
        upper: quantile(0.95),
    }
}

pub fn estimate(curves: &Curves) -> Result<Results, &'static str> {
    let (demo, maturities, dates, rates) = curves.model_inputs();
    let monthly: BTreeMap<_, _> = dates
        .iter()
        .zip(rates)
        .map(|(date, row)| {
            let date = date.parse::<NaiveDate>().expect("data ISO validada");
            ((date.year(), date.month()), row)
        })
        .collect();
    if monthly.len() < 18 {
        return Err("Os modelos precisam de pelo menos 18 meses consecutivos de curvas.");
    }
    let month_indices: Vec<_> = monthly
        .keys()
        .map(|&(year, month)| year * 12 + month as i32)
        .collect();
    if month_indices.windows(2).any(|pair| pair[1] - pair[0] != 1) {
        return Err(
            "Há meses sem observação na série. Forneça curvas para todos os meses do período.",
        );
    }
    let months: Vec<_> = monthly
        .keys()
        .map(|&(year, month)| format!("{year:04}-{month:02}"))
        .collect();
    let monthly: Vec<_> = monthly.into_values().collect();
    let short = maturities
        .iter()
        .position(|&months| months == 12)
        .expect("vértice de 12 meses");
    let long = maturities
        .iter()
        .position(|&months| months == 60)
        .expect("vértice de 60 meses");
    let levels: Vec<_> = monthly.iter().map(|row| [row[short], row[long]]).collect();
    let changes: Vec<Vec<f64>> = monthly
        .windows(2)
        .map(|rows| {
            rows[1]
                .iter()
                .zip(rows[0])
                .map(|(current, previous)| current - previous)
                .collect()
        })
        .collect();
    let tvp_changes: Vec<_> = changes.iter().map(|row| [row[short], row[long]]).collect();
    let bvar = bvar(&levels)
        .ok_or("A estimação do BVAR falhou. Confira a escala e a qualidade das taxas.")?;
    let hierarchical = hierarchical(&changes);
    let tvp = tvp_var(&months[1..], &tvp_changes);
    Ok(Results {
        demo,
        maturities: maturities.to_vec(),
        months,
        levels,
        bvar,
        hierarchical,
        tvp,
    })
}

fn regressors(row: [f64; 2]) -> Vector3<f64> {
    Vector3::new(1.0, row[0], row[1])
}

fn bvar(levels: &[[f64; 2]]) -> Option<Vec<[Interval; 2]>> {
    // Conjugate matrix-normal / inverse-Wishart VAR(1), centered on a random walk.
    let prior_precision = Matrix3::from_diagonal(&Vector3::new(0.01, 4.0, 4.0));
    let prior_mean = Coefficients::from_row_slice(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    let mut precision = prior_precision;
    let mut rhs = prior_precision * prior_mean;
    for rows in levels.windows(2) {
        let x = regressors(rows[0]);
        precision += x * x.transpose();
        rhs += x * Vector2::from(rows[1]).transpose();
    }
    let decomposition = precision.cholesky()?;
    let mean = decomposition.solve(&rhs);
    let coefficient_factor = decomposition.inverse().cholesky()?.l();
    let deviation = mean - prior_mean;
    let mut scale =
        Matrix2::identity() * 0.04 + deviation.transpose() * prior_precision * deviation;
    for rows in levels.windows(2) {
        let error = Vector2::from(rows[1]) - mean.transpose() * regressors(rows[0]);
        scale += error * error.transpose();
    }
    let scale_factor = scale.cholesky()?.l();
    let df = (levels.len() - 1 + 4) as f64;
    let chi_1 = ChiSquared::new(df).ok()?;
    let chi_2 = ChiSquared::new(df - 1.0).ok()?;
    let mut rng = StdRng::seed_from_u64(982);
    let mut draws: [[Vec<f64>; 2]; HORIZON] =
        std::array::from_fn(|_| std::array::from_fn(|_| Vec::with_capacity(DRAWS)));
    for _ in 0..DRAWS {
        let bartlett = Matrix2::new(
            chi_1.sample(&mut rng).sqrt(),
            0.0,
            StandardNormal.sample(&mut rng),
            chi_2.sample(&mut rng).sqrt(),
        );
        let innovation_factor = scale_factor * bartlett.try_inverse()?.transpose();
        let perturbation = Coefficients::from_fn(|_, _| StandardNormal.sample(&mut rng));
        let coefficients = mean + coefficient_factor * perturbation * innovation_factor.transpose();
        let mut state = Vector2::from(*levels.last()?);
        for step in &mut draws {
            let shock = Vector2::from_fn(|_, _| StandardNormal.sample(&mut rng));
            state = coefficients.transpose() * regressors(state.into()) + innovation_factor * shock;
            if !state.iter().all(|value| value.is_finite()) {
                return None;
            }
            for (samples, value) in step.iter_mut().zip(state.iter()) {
                samples.push(*value);
            }
        }
    }
    Some(draws.into_iter().map(|step| step.map(interval)).collect())
}

fn hierarchical(changes: &[Vec<f64>]) -> Vec<HierarchicalEstimate> {
    // Normal means with a shared population mean and inverse-gamma variance priors.
    let n = changes.len() as f64;
    let k = changes[0].len();
    let raw: Vec<f64> = (0..k)
        .map(|i| changes.iter().map(|row| row[i]).sum::<f64>() / n)
        .collect();
    let within: f64 = changes
        .iter()
        .flat_map(|row| row.iter().zip(&raw))
        .map(|(value, mean)| (value - mean).powi(2))
        .sum();
    let mut means = raw.clone();
    let mut residual = 0.1;
    let mut between = 0.05;
    let mut samples = vec![Vec::with_capacity(DRAWS); k];
    let mut rng = StdRng::seed_from_u64(639);
    let normal = |rng: &mut StdRng| -> f64 { StandardNormal.sample(rng) };
    let inverse_gamma = |shape, scale, rng: &mut StdRng| {
        scale
            / Gamma::<f64>::new(shape, 1.0)
                .expect("shape positiva")
                .sample(rng)
    };
    for draw in 0..(DRAWS + 500) {
        let variance: f64 = 1.0 / (1.0 + k as f64 / between);
        let population =
            variance * means.iter().sum::<f64>() / between + variance.sqrt() * normal(&mut rng);
        let variance: f64 = 1.0 / (n / residual + 1.0 / between);
        for i in 0..k {
            means[i] = variance * (n * raw[i] / residual + population / between)
                + variance.sqrt() * normal(&mut rng);
            if draw >= 500 {
                samples[i].push(means[i]);
            }
        }
        let between_sum = means
            .iter()
            .map(|mean| (mean - population).powi(2))
            .sum::<f64>();
        let residual_sum = within
            + n * means
                .iter()
                .zip(&raw)
                .map(|(mean, raw)| (mean - raw).powi(2))
                .sum::<f64>();
        between = inverse_gamma(2.0 + k as f64 / 2.0, 0.01 + between_sum / 2.0, &mut rng);
        residual = inverse_gamma(
            2.0 + n * k as f64 / 2.0,
            0.04 + residual_sum / 2.0,
            &mut rng,
        );
    }
    raw.into_iter()
        .zip(samples)
        .map(|(raw, draws)| HierarchicalEstimate {
            raw,
            pooled: interval(draws),
        })
        .collect()
}

fn tvp_var(months: &[String], changes: &[[f64; 2]]) -> Vec<TimeVaryingEstimate> {
    // Two observation equations with independent errors and random-walk coefficients.
    const CALIBRATION: usize = 8;
    let mut states = [Vector3::zeros(); 2];
    let mut covariance = [Matrix3::identity() * 0.5; 2];
    let q = Matrix3::from_diagonal(&Vector3::new(0.0001, 0.0025, 0.0025));
    let noise: [f64; 2] = std::array::from_fn(|i| {
        let initial = &changes[..CALIBRATION];
        let mean = initial.iter().map(|row| row[i]).sum::<f64>() / CALIBRATION as f64;
        let variance = initial
            .iter()
            .map(|row| (row[i] - mean).powi(2))
            .sum::<f64>()
            / (CALIBRATION - 1) as f64;
        variance.max(0.0001)
    });
    let mut output = Vec::new();
    for t in CALIBRATION..changes.len() {
        let x = regressors(changes[t - 1]);
        for i in 0..2 {
            let predicted = covariance[i] + q;
            let gain = predicted * x / ((x.transpose() * predicted * x)[0] + noise[i]);
            states[i] += gain * (changes[t][i] - x.dot(&states[i]));
            let update = Matrix3::identity() - gain * x.transpose();
            covariance[i] =
                update * predicted * update.transpose() + noise[i] * gain * gain.transpose();
        }
        let band = |equation: usize, column: usize| {
            let median = states[equation][column];
            let radius = 1.644_853_626_951 * covariance[equation][(column, column)].max(0.0).sqrt();
            Interval {
                median,
                lower: median - radius,
                upper: median + radius,
            }
        };
        output.push(TimeVaryingEstimate {
            month: months[t].clone(),
            short_to_long: band(1, 1),
            long_to_short: band(0, 2),
        });
    }
    output
}
