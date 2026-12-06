use macrocurva::{analytics, curves::Curves};
use std::{fs, path::PathBuf};

fn csv_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "macrocurva-{name}-{}-{}.csv",
        std::process::id(),
        unique_id()
    ))
}

fn unique_id() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock after epoch")
        .as_nanos()
}

fn curves_from_csv(name: &str, body: &str) -> Curves {
    let path = csv_path(name);
    fs::write(&path, body).expect("write test CSV");
    let curves = Curves::from_csv(&path).expect("valid test CSV");
    fs::remove_file(path).expect("remove test CSV");
    curves
}

#[test]
fn demo_analysis_has_factors_and_adjacent_forwards() {
    let analysis = analytics::analyze(&Curves::demo()).expect("demo analysis");

    assert_eq!(analysis.series.len(), 36);
    assert_eq!(analysis.maturities_months.len(), 14);
    assert_eq!(analysis.series[0].forwards.len(), 13);
    assert!(analysis
        .series
        .iter()
        .all(|series| series.level_pct.is_finite()
            && series.slope_pct.is_finite()
            && series.curvature_pct.is_some_and(|value| value.is_finite())));
}

#[test]
fn forwards_use_simple_annualized_rates_between_observed_vertices() {
    let curves = curves_from_csv(
        "forward",
        "date,maturity_months,rate_pct\n2025-01-02,12,10\n2025-01-02,24,12\n2025-01-02,60,15\n2025-02-03,12,10\n2025-02-03,24,12\n2025-02-03,60,15\n",
    );

    let analysis = analytics::analyze(&curves).expect("analysis");
    let forward = &analysis.series[0].forwards[0];

    assert_eq!((forward.start_months, forward.end_months), (12, 24));
    assert!((forward.rate_pct - 14.0).abs() < 1e-12);
}

#[test]
fn zero_scenario_preserves_the_base_curve() {
    let curves = Curves::demo();
    let result = analytics::scenario(
        &curves,
        "2025-12-01",
        analytics::ScenarioShock {
            level_bp: 0.0,
            slope_bp: 0.0,
            curvature_bp: 0.0,
        },
    )
    .expect("zero scenario");

    assert_eq!(result.base_rates_pct, result.scenario_rates_pct);
}

#[test]
fn level_scenario_uses_basis_points_as_percentage_points() {
    let curves = Curves::demo();
    let result = analytics::scenario(
        &curves,
        "2025-12-01",
        analytics::ScenarioShock {
            level_bp: 100.0,
            slope_bp: 0.0,
            curvature_bp: 0.0,
        },
    )
    .expect("level scenario");

    assert!(result
        .base_rates_pct
        .iter()
        .zip(result.scenario_rates_pct)
        .all(|(base, scenario)| (scenario - base - 1.0).abs() < 1e-12));
}

#[test]
fn slope_scenario_is_bounded_to_the_curve_anchors() {
    let curves = Curves::demo();
    let result = analytics::scenario(
        &curves,
        "2025-12-01",
        analytics::ScenarioShock {
            level_bp: 0.0,
            slope_bp: 100.0,
            curvature_bp: 0.0,
        },
    )
    .expect("slope scenario");

    let short = result
        .maturities_months
        .iter()
        .position(|&maturity| maturity == 12)
        .expect("12-month vertex");
    let long = result
        .maturities_months
        .iter()
        .position(|&maturity| maturity == 60)
        .expect("60-month vertex");
    let beyond_long = result
        .maturities_months
        .iter()
        .position(|&maturity| maturity == 120)
        .expect("120-month vertex");

    assert!((result.scenario_rates_pct[short] - result.base_rates_pct[short]).abs() < 1e-12);
    assert!((result.scenario_rates_pct[long] - result.base_rates_pct[long] - 1.0).abs() < 1e-12);
    assert!(
        (result.scenario_rates_pct[beyond_long] - result.base_rates_pct[beyond_long] - 1.0).abs()
            < 1e-12
    );
}

#[test]
fn nonzero_curvature_shock_requires_an_inner_vertex() {
    let curves = curves_from_csv(
        "curvature",
        "date,maturity_months,rate_pct\n2025-01-02,12,10\n2025-01-02,60,15\n2025-02-03,12,10\n2025-02-03,60,15\n",
    );

    let error = match analytics::scenario(
        &curves,
        "2025-02-03",
        analytics::ScenarioShock {
            level_bp: 0.0,
            slope_bp: 0.0,
            curvature_bp: 1.0,
        },
    ) {
        Ok(_) => panic!("curvature must require an anchor"),
        Err(error) => error,
    };

    assert_eq!(error, analytics::AnalyticsError::CurvatureUnavailable);
}

#[test]
fn non_finite_forward_result_is_rejected() {
    let curves = curves_from_csv(
        "overflow",
        "date,maturity_months,rate_pct\n2025-01-02,12,1e308\n2025-01-02,60,1e308\n2025-02-03,12,1e308\n2025-02-03,60,1e308\n",
    );

    let error = match analytics::analyze(&curves) {
        Ok(_) => panic!("non-finite forwards must be rejected"),
        Err(error) => error,
    };

    assert_eq!(error, analytics::AnalyticsError::NonFiniteResult);
}

#[test]
fn non_finite_factor_result_is_rejected() {
    let curves = curves_from_csv(
        "factor-overflow",
        "date,maturity_months,rate_pct\n2025-01-02,12,-1e308\n2025-01-02,36,0\n2025-01-02,60,1e308\n2025-02-03,12,-1e308\n2025-02-03,36,0\n2025-02-03,60,1e308\n",
    );

    let error = match analytics::analyze(&curves) {
        Ok(_) => panic!("non-finite factors must be rejected"),
        Err(error) => error,
    };

    assert_eq!(error, analytics::AnalyticsError::NonFiniteResult);
}
