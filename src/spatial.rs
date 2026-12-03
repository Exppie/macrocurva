use nalgebra::{DMatrix, DVector, SVD};
use rand::{rngs::StdRng, SeedableRng};
use rand_distr::{Distribution, StandardNormal};
use serde::Serialize;

const SIDE: usize = 6;
const N: usize = SIDE * SIDE;
const VARIABLES: [&str; 2] = ["Acesso ao transporte", "Escolaridade"];

#[derive(Serialize)]
pub struct SpatialDemo {
    side: usize,
    observed: Vec<f64>,
    models: [SpatialModel; 2],
}

#[derive(Serialize)]
struct SpatialModel {
    name: &'static str,
    rho: f64,
    aic: f64,
    variables: Vec<Impacts>,
}

#[derive(Serialize)]
struct Impacts {
    name: &'static str,
    direct: f64,
    indirect: f64,
    total: f64,
    // Rows are receiving regions, columns are shock origins.
    matrix: DMatrixValues,
}

type DMatrixValues = Vec<Vec<f64>>;

fn weights() -> DMatrix<f64> {
    let mut matrix = DMatrix::zeros(N, N);
    for i in 0..N {
        let mut neighbors = Vec::with_capacity(4);
        for j in 0..N {
            if (i / SIDE).abs_diff(j / SIDE) + (i % SIDE).abs_diff(j % SIDE) == 1 {
                neighbors.push(j);
            }
        }
        for &j in &neighbors {
            matrix[(i, j)] = 1.0 / neighbors.len() as f64;
        }
    }
    matrix
}

pub fn example() -> Option<SpatialDemo> {
    let w = weights();
    let identity = DMatrix::identity(N, N);
    let mut rng = StdRng::seed_from_u64(711);
    let mut draw = || -> f64 { StandardNormal.sample(&mut rng) };
    let attributes = DMatrix::from_fn(N, 2, |i, k| {
        let row = i / SIDE;
        let column = i % SIDE;
        let trend = if k == 0 { column } else { row } as f64 - 2.5;
        trend * 0.55 + 0.75 * draw()
    });
    let lagged = &w * &attributes;
    let innovation = DVector::from_fn(N, |_, _| 0.55 * draw());
    let signal = DVector::from_element(N, 36.0)
        + &attributes * DVector::from_column_slice(&[1.4, 0.9])
        + &lagged * DVector::from_column_slice(&[0.75, 0.40])
        + innovation;
    let y = (&identity - 0.42 * &w).lu().solve(&signal)?;
    let sar = DMatrix::from_columns(&[
        DVector::from_element(N, 1.0),
        attributes.column(0).into_owned(),
        attributes.column(1).into_owned(),
    ]);
    let sdm = DMatrix::from_columns(&[
        sar.column(0).into_owned(),
        sar.column(1).into_owned(),
        sar.column(2).into_owned(),
        lagged.column(0).into_owned(),
        lagged.column(1).into_owned(),
    ]);
    Some(SpatialDemo {
        side: SIDE,
        observed: y.as_slice().to_vec(),
        models: [
            fit("Durbin espacial (SDM)", &sdm, &w, &y)?,
            fit("Autorregressivo espacial (SAR)", &sar, &w, &y)?,
        ],
    })
}

fn fit(
    name: &'static str,
    design: &DMatrix<f64>,
    w: &DMatrix<f64>,
    y: &DVector<f64>,
) -> Option<SpatialModel> {
    // For each rho, regress (I - rho W)y on the exogenous design.
    let identity = DMatrix::identity(N, N);
    let solver = SVD::new(design.clone(), true, true)
        .pseudo_inverse(1e-10)
        .ok()?;
    let wy = w * y;
    let coefficients = &solver * y;
    let lag_coefficients = solver * &wy;
    let residual = y - design * &coefficients;
    let lag_residual = wy - design * &lag_coefficients;
    let log_likelihood = |rho: f64| {
        let rss = (&residual - rho * &lag_residual).norm_squared();
        let log_jacobian = (&identity - rho * w).lu().determinant().abs().ln();
        let n = N as f64;
        log_jacobian - n / 2.0 * ((2.0 * std::f64::consts::PI * rss / n).ln() + 1.0)
    };
    // A grid brackets the maximum before local refinement on the stable domain.
    let step = 0.01;
    let best = (-99..=99)
        .map(|k| k as f64 * step)
        .max_by(|&a, &b| log_likelihood(a).total_cmp(&log_likelihood(b)))?;
    let (mut lo, mut hi) = ((best - step).max(-0.99), (best + step).min(0.99));
    for _ in 0..35 {
        let third = (hi - lo) / 3.0;
        if log_likelihood(lo + third) < log_likelihood(hi - third) {
            lo += third;
        } else {
            hi -= third;
        }
    }
    let rho = (lo + hi) / 2.0;
    let beta = coefficients - rho * lag_coefficients;
    let multiplier = (&identity - rho * w).lu();
    let mut variables = Vec::new();
    for (i, name) in VARIABLES.into_iter().enumerate() {
        let theta = if design.ncols() == 5 {
            beta[i + 3]
        } else {
            0.0
        };
        let impacts = multiplier.solve(&(beta[i + 1] * &identity + theta * w))?;
        let direct = impacts.trace() / N as f64;
        let total = impacts.sum() / N as f64;
        let matrix = impacts
            .row_iter()
            .map(|row| row.iter().copied().collect())
            .collect();
        variables.push(Impacts {
            name,
            direct,
            indirect: total - direct,
            total,
            matrix,
        });
    }
    Some(SpatialModel {
        name,
        rho,
        aic: 2.0 * (design.ncols() + 2) as f64 - 2.0 * log_likelihood(rho),
        variables,
    })
}
