mod api;

use axum::{extract::Query, http::StatusCode, response::Html, routing::get, Json, Router};
use leptos::prelude::*;
use macrocurva::{curves::Curves, models, spatial};
use std::{net::SocketAddr, sync::Arc};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let curves = match std::env::var_os("CURVES_CSV") {
        Some(path) => Curves::from_csv(path)?,
        None => Curves::demo(),
    };
    let model_results = Arc::new(
        models::estimate(&curves)
            .map(Arc::new)
            .map_err(|message| (StatusCode::UNPROCESSABLE_ENTITY, message)),
    );
    let curves = Arc::new(curves);
    let spatial_demo = spatial::example().map(Arc::new);
    let analytics_curves = Arc::clone(&curves);
    let scenario_curves = Arc::clone(&curves);
    let app = Router::new()
        .route("/espacial", get(spatial_page))
        .route(
            "/api/espacial",
            get(move || {
                let demo = spatial_demo.clone();
                async move { demo.map(Json).ok_or(StatusCode::INTERNAL_SERVER_ERROR) }
            }),
        )
        .route(
            "/spatial.js",
            get(|| async {
                asset(
                    "text/javascript; charset=utf-8",
                    include_str!("../static/spatial.js"),
                )
            }),
        )
        .route("/", get(index))
        .route("/econometria", get(econometrics))
        .route(
            "/api/modelos",
            get(move || {
                let results = Arc::clone(&model_results);
                async move {
                    match results.as_ref() {
                        Ok(results) => Ok(Json(results.clone())),
                        Err(error) => Err(*error),
                    }
                }
            }),
        )
        .route(
            "/api/analise",
            get(move || {
                let curves = Arc::clone(&analytics_curves);
                async move {
                    macrocurva::analytics::analyze(&curves)
                        .map(Json)
                        .map_err(|error| {
                            api::analytics_error(StatusCode::UNPROCESSABLE_ENTITY, error)
                        })
                }
            }),
        )
        .route(
            "/api/analise/cenario",
            get(move |Query(query): Query<api::ScenarioQuery>| {
                let curves = Arc::clone(&scenario_curves);
                async move { api::scenario_response(&curves, query).await }
            }),
        )
        .route(
            "/models.js",
            get(|| async {
                asset(
                    "text/javascript; charset=utf-8",
                    include_str!("../static/models.js"),
                )
            }),
        )
        .route(
            "/api/curvas",
            get(move || {
                let curves = Arc::clone(&curves);
                async move { Json(curves) }
            }),
        )
        .route(
            "/app.css",
            get(|| async { asset("text/css; charset=utf-8", include_str!("../static/app.css")) }),
        )
        .route(
            "/app.js",
            get(|| async {
                asset(
                    "text/javascript; charset=utf-8",
                    include_str!("../static/app.js"),
                )
            }),
        )
        .route(
            "/plotly.min.js",
            get(|| async {
                asset(
                    "text/javascript; charset=utf-8",
                    include_str!("../static/plotly.min.js"),
                )
            }),
        );
    let address: SocketAddr = std::env::var("APP_ADDR")
        .unwrap_or_else(|_| "0.0.0.0:3000".into())
        .parse()?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    println!("Macrocurva em {}", listener.local_addr()?);
    axum::serve(listener, app).await?;
    Ok(())
}

fn asset(
    content_type: &'static str,
    body: &'static str,
) -> ([(&'static str, &'static str); 1], &'static str) {
    ([("content-type", content_type)], body)
}

async fn index() -> Html<String> {
    let page = view! {
        <html lang="pt-BR">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <meta name="theme-color" content="#0a101a"/>
                <title>"Macrocurva | Curva de juros brasileira"</title>
                <link rel="stylesheet" href="/app.css"/>
                <script defer src="/plotly.min.js"></script>
                <script defer src="/app.js"></script>
            </head>
            <body>
                <Navigation active="/"/>
                <main class="container">
                    <div class="intro">
                        <div><h1>"Curva de juros brasileira"</h1>
                        <p>"Explore a evolução das taxas nominais por prazo e compare duas datas."</p></div>
                        <span id="source" class="source" hidden></span>
                    </div>
                    <div class="metrics">
                        <Metric label="Taxa de 1 ano" id="one"/>
                        <Metric label="Taxa de 5 anos" id="five"/>
                        <Metric label="Inclinação de 1 a 5 anos" id="slope"/>
                    </div>
                    <section class="panel" aria-labelledby="history-title">
                        <div class="panel-heading">
                            <div><h2 id="history-title">"Evolução da curva"</h2><p>"Taxas nominais anualizadas por data e prazo constante"</p></div>
                            <div class="controls">
                                <label>"Observações" <select id="range" disabled><option value="12">"Últimas 12"</option><option value="24" selected>"Últimas 24"</option><option value="all">"Todas"</option></select></label>
                                <div class="toggle" role="group" aria-label="Visualização">
                                    <button id="surface" type="button" aria-pressed="true" disabled>"Superfície 3D"</button>
                                    <button id="heatmap" type="button" aria-pressed="false" disabled>"Mapa de calor"</button>
                                </div>
                            </div>
                        </div>
                        <div id="history" class="chart history" role="region" aria-label="Histórico da curva de juros"></div>
                        <p id="status" class="status" role="status">"Carregando as curvas…"</p>
                    </section>
                    <section class="panel" aria-labelledby="comparison-title">
                        <div class="panel-heading">
                            <div><h2 id="comparison-title">"Comparação entre datas"</h2><p>"Veja como a curva mudou em cada prazo."</p></div>
                            <div class="controls">
                                <label>"Data de referência" <select id="current" disabled></select></label>
                                <label>"Data de comparação" <select id="previous" disabled></select></label>
                            </div>
                        </div>
                        <div id="comparison" class="chart comparison" role="region" aria-label="Comparação de curvas de juros"></div>
                        <details><summary>"Ver tabela de taxas e diferenças"</summary><div class="table-wrap"><table>
                            <caption class="sr-only">"Taxas nominais e diferença por prazo"</caption>
                            <thead><tr><th scope="col">"Prazo"</th><th id="table-current" scope="col">"Referência"</th><th id="table-previous" scope="col">"Comparação"</th><th scope="col">"Diferença (pb)"</th></tr></thead>
                            <tbody id="rates"></tbody>
                        </table></div></details>
                    </section>
                    <section class="panel" aria-labelledby="analytics-title">
                        <div class="panel-heading">
                            <div><h2 id="analytics-title">"Curva analítica"</h2>
                                <p>"Fatores observáveis, forwards entre vértices e cenário em pontos-base."</p></div>
                            <label>"Data" <select id="analytics-date" disabled></select></label>
                        </div>
                        <div class="metrics analytics-metrics">
                            <Metric label="Nível · 12 meses" id="analytics-level"/>
                            <Metric label="Inclinação · 12–60 meses" id="analytics-slope"/>
                            <Metric label="Curvatura · vértice interno" id="analytics-curvature"/>
                        </div>
                        <div class="scenario-controls" aria-label="Choques do cenário">
                            <label>"Nível (pb)" <input id="scenario-level" type="range" min="-300" max="300" value="0" step="1" disabled/><output id="scenario-level-output" for="scenario-level">"0 pb"</output></label>
                            <label>"Inclinação (pb)" <input id="scenario-slope" type="range" min="-300" max="300" value="0" step="1" disabled/><output id="scenario-slope-output" for="scenario-slope">"0 pb"</output></label>
                            <label>"Curvatura (pb)" <input id="scenario-curvature" type="range" min="-300" max="300" value="0" step="1" disabled/><output id="scenario-curvature-output" for="scenario-curvature">"0 pb"</output></label>
                        </div>
                        <div id="analytics-chart" class="chart comparison" role="region" aria-label="Curva base e curva de cenário"></div>
                        <p id="analytics-status" class="status" role="status" aria-live="polite">"Carregando a análise…"</p>
                        <div class="table-wrap">
                            <table id="analytics-table">
                                <caption>"Taxas observadas e cenário por prazo"</caption>
                                <thead><tr><th scope="col">"Prazo"</th><th scope="col">"Base (% a.a.)"</th><th scope="col">"Cenário (% a.a.)"</th><th scope="col">"Forward (% a.a.)"</th></tr></thead>
                                <tbody id="analytics-rates"></tbody>
                            </table>
                        </div>
                    </section>
                    <section class="panel" aria-labelledby="correlation-title">
                        <div class="panel-heading">
                            <div><h2 id="correlation-title">"Correlação por prazo"</h2>
                                <p>"Coeficiente de Pearson entre as taxas da curva no período selecionado."</p></div>
                            <div class="controls">
                                <label>"Série" <select id="correlation-mode" disabled>
                                    <option value="changes" selected>"Variações das taxas"</option>
                                    <option value="levels">"Níveis das taxas"</option>
                                </select></label>
                            </div>
                        </div>
                        <div id="correlation" class="chart correlation" role="region" aria-label="Matriz de correlação por prazo" hidden></div>
                        <p id="correlation-status" class="status" role="status">"Carregando as observações…"</p>
                    </section>
                    <footer id="method"></footer>
                </main>
            </body>
        </html>
    };
    Html(format!("<!doctype html>{}", page.to_html()))
}

#[component]
fn Metric(label: &'static str, id: &'static str) -> impl IntoView {
    view! {
        <article class="metric">
            <h2>{label}</h2><strong id=format!("{id}-value")>"—"</strong>
            <p id=format!("{id}-detail")></p>
        </article>
    }
}

#[component]
fn Navigation(active: &'static str) -> impl IntoView {
    view! {
        <header class="top">
            <div class="container masthead">
                <a class="brand" href="/"><span class="mark" aria-hidden="true">"∿"</span> "Macrocurva"</a>
                <nav class="tabs" aria-label="Módulos">
                    <a href="/" aria-current=(active == "/").then_some("page")>"Curva de juros"</a>
                    <a href="/econometria" aria-current=(active == "/econometria").then_some("page")>"Econometria"</a>
                    <a href="/espacial" aria-current=(active == "/espacial").then_some("page")>"Econometria espacial"</a>
                </nav>
            </div>
        </header>
    }
}

async fn econometrics() -> Html<String> {
    let page = view! {
        <html lang="pt-BR">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <title>"Macrocurva | Econometria"</title>
                <link rel="stylesheet" href="/app.css"/>
                <script defer src="/plotly.min.js"></script>
                <script defer src="/models.js"></script>
            </head>
            <body>
                <Navigation active="/econometria"/>
                <main class="container">
                    <div class="intro">
                        <div><h1>"Modelos econométricos"</h1>
                        <p id="model-sample">"Um retrato da curva de juros na última observação de cada mês."</p></div>
                        <span id="model-source" class="source" hidden></span>
                    </div>
                    <p id="model-status" class="status" role="status">"Carregando os modelos…"</p>
                    <div id="model-charts" hidden>
                        <section class="panel" aria-labelledby="bvar-title">
                            <div class="panel-heading">
                                <div><h2 id="bvar-title">"BVAR · Previsão das taxas"</h2>
                                <p>"Seis meses de projeção com intervalo preditivo de 90%."</p></div>
                                <label>"Prazo" <select id="bvar-series">
                                    <option value="0">"1 ano"</option><option value="1">"5 anos"</option>
                                </select></label>
                            </div>
                            <div id="bvar" class="chart model-chart" role="region" aria-label="Histórico e previsão BVAR"></div>
                            <p class="status">"VAR bayesiano de uma defasagem em níveis, com prior centrado em passeio aleatório."</p>
                        </section>
                        <section class="panel" aria-labelledby="hierarchy-title">
                            <div class="panel-heading"><div><h2 id="hierarchy-title">"BHHE · Modelo hierárquico bayesiano"</h2>
                            <p>"Compare a média observada da variação mensal com a estimativa que compartilha informação entre prazos."</p></div></div>
                            <div id="hierarchical" class="chart model-chart" role="region" aria-label="Médias mensais por prazo com intervalos de credibilidade"></div>
                            <p class="status">"Intervalos de credibilidade de 90%. O modelo assume erros independentes condicionais às médias por prazo e variância residual comum."</p>
                        </section>
                        <section class="panel" aria-labelledby="tvp-title">
                            <div class="panel-heading">
                                <div><h2 id="tvp-title">"TVP-VAR · Coeficientes ao longo do tempo"</h2>
                                <p>"Associação entre a variação defasada de uma taxa e a variação corrente da outra."</p></div>
                                <label>"Coeficiente" <select id="tvp-direction">
                                    <option value="short_to_long">"1 ano sobre 5 anos"</option>
                                    <option value="long_to_short">"5 anos sobre 1 ano"</option>
                                </select></label>
                            </div>
                            <div id="tvp" class="chart model-chart" role="region" aria-label="Coeficiente variável no tempo com intervalo de 90%"></div>
                            <p class="status">"VAR de uma defasagem em variações mensais. O filtro de Kalman estima coeficientes que seguem passeio aleatório, com variâncias fixas."</p>
                        </section>
                    </div>
                </main>
            </body>
        </html>
    };
    Html(format!("<!doctype html>{}", page.to_html()))
}

async fn spatial_page() -> Html<String> {
    let page = view! {
        <html lang="pt-BR">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <title>"Macrocurva | Econometria espacial"</title>
                <link rel="stylesheet" href="/app.css"/>
                <script defer src="/plotly.min.js"></script>
                <script defer src="/spatial.js"></script>
            </head>
            <body>
                <Navigation active="/espacial"/>
                <main class="container">
                    <div class="intro">
                        <div><h1>"Econometria espacial"</h1>
                        <p>"Explore como uma mudança local se propaga entre regiões vizinhas."</p></div>
                        <span class="source">"Dados simulados"</span>
                    </div>
                    <p id="spatial-status" class="status" role="status">"Carregando as estimativas…"</p>
                    <div id="spatial-results" hidden>
                        <section class="panel" aria-labelledby="effects-title">
                            <div class="panel-heading">
                                <div><h2 id="effects-title">"Impactos médios sobre o emprego"</h2>
                                <p>"Variação estimada da taxa de emprego, em pontos percentuais, por unidade do indicador."</p></div>
                                <div class="controls">
                                    <label>"Modelo" <select id="spatial-model"></select></label>
                                    <label>"Indicador" <select id="spatial-variable"></select></label>
                                </div>
                            </div>
                            <div class="metrics spatial-metrics">
                                <Metric id="direct" label="Efeito direto"/>
                                <Metric id="indirect" label="Efeito indireto"/>
                                <Metric id="total" label="Efeito total"/>
                            </div>
                            <p id="spatial-fit" class="status" aria-live="polite"></p>
                        </section>
                        <section class="panel" aria-labelledby="map-title">
                            <div class="panel-heading">
                                <div><h2 id="map-title">"Choque em uma região"</h2>
                                <p>"Eleve o indicador selecionado em uma unidade e veja a resposta em cada região."</p></div>
                                <label>"Região de origem" <select id="spatial-origin"></select></label>
                            </div>
                            <div id="spatial-map" class="chart model-chart" role="region" aria-label="Mapa de impactos nas regiões simuladas"></div>
                            <p id="spatial-response" class="status" aria-live="polite"></p>
                        </section>
                        <footer>"As 36 regiões formam uma grade fictícia. Duas regiões são vizinhas quando compartilham uma borda. O modelo Durbin (SDM) inclui as características dos vizinhos e a defasagem espacial da taxa de emprego. O SAR inclui apenas a defasagem espacial da taxa de emprego como termo espacial."</footer>
                    </div>
                </main>
            </body>
        </html>
    };
    Html(format!("<!doctype html>{}", page.to_html()))
}
