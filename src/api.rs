use axum::{http::StatusCode, Json};
use macrocurva::{analytics, curves::Curves};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub(crate) struct ScenarioQuery {
    pub(crate) date: Option<String>,
    pub(crate) level_bp: Option<String>,
    pub(crate) slope_bp: Option<String>,
    pub(crate) curvature_bp: Option<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct ApiError {
    code: &'static str,
    message: String,
}

type ApiResult<T> = Result<Json<T>, (StatusCode, Json<ApiError>)>;

pub(crate) async fn scenario_response(
    curves: &Curves,
    query: ScenarioQuery,
) -> ApiResult<analytics::ScenarioResponse> {
    let date = query.date.ok_or_else(|| {
        api_error(
            StatusCode::BAD_REQUEST,
            "invalid_query",
            "Informe o parâmetro date no formato YYYY-MM-DD.",
        )
    })?;
    let shock = analytics::ScenarioShock {
        level_bp: query_number(query.level_bp, "level_bp")?,
        slope_bp: query_number(query.slope_bp, "slope_bp")?,
        curvature_bp: query_number(query.curvature_bp, "curvature_bp")?,
    };
    analytics::scenario(curves, &date, shock)
        .map(Json)
        .map_err(|error| analytics_error(StatusCode::UNPROCESSABLE_ENTITY, error))
}

fn query_number(value: Option<String>, name: &str) -> Result<f64, (StatusCode, Json<ApiError>)> {
    let value = value.unwrap_or_else(|| "0".to_owned());
    let value = value.parse::<f64>().map_err(|_| {
        api_error(
            StatusCode::BAD_REQUEST,
            "invalid_query",
            format!("O parâmetro {name} deve ser um número finito."),
        )
    })?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(api_error(
            StatusCode::BAD_REQUEST,
            "invalid_query",
            format!("O parâmetro {name} deve ser um número finito."),
        ))
    }
}

pub(crate) fn analytics_error(
    status: StatusCode,
    error: analytics::AnalyticsError,
) -> (StatusCode, Json<ApiError>) {
    let code = match &error {
        analytics::AnalyticsError::DateNotFound(_) => "date_not_found",
        analytics::AnalyticsError::CurvatureUnavailable => "curvature_unavailable",
        analytics::AnalyticsError::NonFiniteShock => "invalid_shock",
        analytics::AnalyticsError::NonFiniteResult => "invalid_result",
        analytics::AnalyticsError::InvalidData(_) => "invalid_data",
    };
    api_error(status, code, error.to_string())
}

fn api_error(
    status: StatusCode,
    code: &'static str,
    message: impl Into<String>,
) -> (StatusCode, Json<ApiError>) {
    (
        status,
        Json(ApiError {
            code,
            message: message.into(),
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_shock_defaults_to_zero() {
        assert_eq!(query_number(None, "level_bp").unwrap(), 0.0);
    }

    #[test]
    fn non_finite_shock_returns_structured_bad_request() {
        let (status, Json(error)) =
            query_number(Some("NaN".to_owned()), "level_bp").expect_err("NaN must be rejected");

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error.code, "invalid_query");
    }
}
