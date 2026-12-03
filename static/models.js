"use strict";

const element = (id) => document.getElementById(id);
const color = "#b988f0";
const axis = { gridcolor: "#28384d", zerolinecolor: "#47617a", automargin: true };
const base = {
  paper_bgcolor: "#101a29", plot_bgcolor: "#101a29",
  font: { color: "#d1ddeb", family: "system-ui, sans-serif" },
  margin: { l: 68, r: 26, t: 15, b: 65 },
  legend: { orientation: "h", y: -.24 },
};
const config = { responsive: true, displaylogo: false, scrollZoom: false };

function draw(id, traces, xaxis, yaxis) {
  return Plotly.react(element(id), traces, {
    ...base, xaxis: { ...axis, ...xaxis }, yaxis: { ...axis, ...yaxis },
  }, config);
}

function band(x, intervals, name, dash = "solid") {
  return [
    { x, y: intervals.map((item) => item.lower), mode: "lines", line: { width: 0 }, showlegend: false, hoverinfo: "skip" },
    { x, y: intervals.map((item) => item.upper), mode: "lines", line: { width: 0 }, fill: "tonexty",
      fillcolor: "rgba(185,136,240,.22)", name: "Intervalo de 90%", hoverinfo: "skip" },
    { x, y: intervals.map((item) => item.median), mode: "lines+markers", line: { color, dash }, marker: { size: 4 }, name,
      hovertemplate: "%{x|%m/%Y}<br>%{y:.3f}<extra>%{fullData.name}</extra>" },
  ];
}

function advanceMonth(month, steps) {
  const [year, number] = month.split("-").map(Number);
  return new Date(Date.UTC(year, number - 1 + steps, 1)).toISOString().slice(0, 10);
}

const dateAxis = { type: "date", tickformat: "%m/%Y" };

async function initialize() {
  const response = await fetch("/api/modelos");
  if (!response.ok) {
    if (response.status === 422) {
      element("model-status").textContent = await response.text();
      return;
    }
    throw new Error(`HTTP ${response.status}`);
  }
  const models = await response.json();
  const last = models.months.at(-1);
  const formatMonth = (month) => month.split("-").reverse().join("/");
  element("model-sample").textContent = `${models.months.length} meses, de ${formatMonth(models.months[0])} a ${formatMonth(last)}. Última curva disponível de cada mês.`;
  element("model-source").textContent = models.demo ? "Dados simulados" : "CSV fornecido localmente";
  element("model-source").hidden = false;
  element("model-charts").hidden = false;
  const dates = models.months.map((month) => `${month}-01`);
  const forecastDates = models.bvar.map((_, i) => advanceMonth(last, i + 1));
  const redrawBvar = () => {
    const index = Number(element("bvar-series").value);
    const observed = models.levels.map((row) => row[index]);
    const intervals = models.bvar.map((row) => row[index]);
    const forecast = band(forecastDates, intervals, "Mediana preditiva", "dash");
    forecast[2].x = [dates.at(-1), ...forecastDates];
    forecast[2].y = [observed.at(-1), ...forecast[2].y];
    return draw("bvar", [
      { x: dates, y: observed, mode: "lines", name: "Observado", line: { color: "#91adfe" } },
      ...forecast,
    ], dateAxis, { title: "Taxa (% a.a.)" });
  };
  const redrawTvp = () => {
    const direction = element("tvp-direction").value;
    const x = models.tvp.map(({ month }) => `${month}-01`);
    return draw("tvp", band(x, models.tvp.map((row) => row[direction]), "Coeficiente filtrado"),
      dateAxis, { title: "Coeficiente (p.p. por p.p.)" });
  };
  const pooled = models.hierarchical.map((row) => row.pooled);
  const x = models.maturities;
  await Promise.all([
    redrawBvar(), redrawTvp(),
    draw("hierarchical", [
      { x, y: models.hierarchical.map((row) => row.raw), mode: "markers", name: "Média observada",
        marker: { color: "#91adfe", size: 8, symbol: "diamond-open" },
        hovertemplate: "%{x} meses<br>%{y:.3f} p.p.<extra>Média observada</extra>" },
      { x, y: pooled.map((row) => row.median), mode: "markers", name: "Mediana posterior",
        marker: { color, size: 7 }, error_y: { type: "data", symmetric: false, color,
          array: pooled.map((row) => row.upper - row.median), arrayminus: pooled.map((row) => row.median - row.lower) },
        hovertemplate: "%{x} meses<br>%{y:.3f} p.p.<extra>Mediana posterior e IC de 90%</extra>" },
    ], { title: "Prazo (meses)" }, { title: "Variação média (p.p.)" }),
  ]);
  element("model-status").textContent = "";
  element("bvar-series").addEventListener("change", () => redrawBvar().catch(reportError));
  element("tvp-direction").addEventListener("change", () => redrawTvp().catch(reportError));
}

function reportError(error) {
  console.error(error);
  element("model-status").textContent = "Falha ao carregar os resultados dos modelos.";
}

initialize().catch(reportError);
