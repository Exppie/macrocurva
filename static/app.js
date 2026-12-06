"use strict";

const element = (id) => document.getElementById(id);
const number = (value, maximumFractionDigits = 2) =>
  new Intl.NumberFormat("pt-BR", { maximumFractionDigits, minimumFractionDigits: maximumFractionDigits }).format(value);
const basisPoints = (value) => `${value >= 0.5 ? "+" : ""}${number(Math.round(value), 0)}`;
const displayDate = (date) => date.split("-").reverse().join("/");
const maturityLabel = (months) => months % 12 === 0 ? `${months / 12}a` : `${months}m`;
const colorScale = [[0, "#36205c"], [.32, "#613690"], [.6, "#9260c4"], [.82, "#c29ae9"], [1, "#eddbff"]];
const config = { responsive: true, displaylogo: false, scrollZoom: false };
const background = "#101a29";
const axis = { gridcolor: "#28384d", zerolinecolor: "#3b4e69", automargin: true };
const layout = {
  paper_bgcolor: background, plot_bgcolor: background, font: { color: "#d1ddeb", family: "system-ui, sans-serif" },
  margin: { l: 65, r: 24, t: 12, b: 64 },
};

// Draw a projected mesh when a browser cannot allocate a WebGL context.
function drawCanvasSurface(container, dates, years, rates, min, max) {
  Plotly.purge(container);
  const canvas = document.createElement("canvas");
  canvas.tabIndex = 0;
  canvas.setAttribute("aria-label", "Superfície 3D. Arraste ou use as setas para girar.");
  container.replaceChildren(canvas);
  const context = canvas.getContext("2d");
  const offsets = dates.map((date) => Date.parse(date));
  const span = offsets.at(-1) - offsets[0];
  let angle = -.65;
  let elevation = .55;

  function paint() {
    const { clientWidth: width, clientHeight: height } = container;
    const ratio = window.devicePixelRatio || 1;
    canvas.width = width * ratio;
    canvas.height = height * ratio;
    context.scale(ratio, ratio);
    const scale = Math.min(width / 3.5, height / 2.6);
    const cosine = Math.cos(angle);
    const sine = Math.sin(angle);
    const project = (x, y, z) => {
      const depth = x * sine + y * cosine;
      return {
        x: width * .5 + scale * (x * cosine - y * sine),
        y: height * .53 + scale * (depth * Math.sin(elevation) - z * Math.cos(elevation)),
        depth: depth * Math.cos(elevation) + z * Math.sin(elevation),
      };
    };
    const normalized = (rate) => max === min ? .5 : (rate - min) / (max - min);
    const mesh = rates.map((row, j) => row.map((rate, i) =>
      project((years[i] - years[0]) / (years.at(-1) - years[0]) * 2.15 - 1.075,
        (offsets[j] - offsets[0]) / span * 1.85 - .925, normalized(rate) - .42)));
    const cells = [];
    for (let j = 0; j < mesh.length - 1; j++) {
      for (let i = 0; i < years.length - 1; i++) {
        const points = [mesh[j][i], mesh[j][i + 1], mesh[j + 1][i + 1], mesh[j + 1][i]];
        const depth = points.reduce((sum, point) => sum + point.depth, 0) / 4;
        const rate = (rates[j][i] + rates[j][i + 1] + rates[j + 1][i + 1] + rates[j + 1][i]) / 4;
        cells.push({ points, depth, rate });
      }
    }
    function polygon(points) {
      context.beginPath();
      context.moveTo(points[0].x, points[0].y);
      points.slice(1).forEach((point) => context.lineTo(point.x, point.y));
      context.closePath();
    }
    polygon([project(-1.075, -.925, -.43), project(1.075, -.925, -.43),
      project(1.075, .925, -.43), project(-1.075, .925, -.43)]);
    context.strokeStyle = "#425a76";
    context.stroke();
    cells.sort((a, b) => a.depth - b.depth);
    for (const { points, rate } of cells) {
      polygon(points);
      context.fillStyle = `hsl(${261 + normalized(rate) * 13} ${49 + normalized(rate) * 46}% ${24 + normalized(rate) * 69}%)`;
      context.fill();
      context.strokeStyle = "#101a2955";
      context.stroke();
    }
    context.fillStyle = "#d1ddeb";
    context.font = "14px system-ui";
    context.fillText(`Prazo · ${maturityLabel(years[0] * 12)} a ${maturityLabel(years.at(-1) * 12)}`, 16, 24);
    context.fillText(`Data · ${displayDate(dates[0])} a ${displayDate(dates.at(-1))}`, 16, 44);
    context.fillText(`Taxa · ${number(min)} a ${number(max)}% a.a.`, 16, height - 14);
  }

  let pointer;
  canvas.addEventListener("pointerdown", (event) => {
    pointer = { x: event.clientX, y: event.clientY };
    canvas.setPointerCapture(event.pointerId);
  });
  canvas.addEventListener("pointermove", (event) => {
    if (!pointer) return;
    angle += (event.clientX - pointer.x) * .012;
    elevation = Math.max(.16, Math.min(1.3, elevation + (event.clientY - pointer.y) * .009));
    pointer = { x: event.clientX, y: event.clientY };
    paint();
  });
  canvas.addEventListener("lostpointercapture", () => { pointer = undefined; });
  canvas.addEventListener("keydown", (event) => {
    if (!["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].includes(event.key)) return;
    event.preventDefault();
    if (event.key === "ArrowLeft") angle -= .13;
    if (event.key === "ArrowRight") angle += .13;
    if (event.key === "ArrowUp") elevation = Math.min(1.3, elevation + .09);
    if (event.key === "ArrowDown") elevation = Math.max(.16, elevation - .09);
    paint();
  });
  const observer = new ResizeObserver(paint);
  observer.observe(container);
  paint();
  return () => {
    observer.disconnect();
    canvas.remove();
  };
}

function correlationMatrix(rows, columnCount) {
  const centered = Array.from({ length: columnCount }, (_, column) => {
    const values = rows.map((row) => row[column]);
    // Subtract the first value before centering to preserve small changes.
    const offsets = values.map((value) => value - values[0]);
    const mean = offsets.reduce((sum, value) => sum + value, 0) / offsets.length;
    const deviations = offsets.map((offset) => offset - mean);
    const norm = Math.sqrt(deviations.reduce((sum, value) => sum + value * value, 0));
    return norm > 0 ? deviations.map((value) => value / norm) : null;
  });
  return centered.map((a) => centered.map((b) => {
    if (!a || !b) return null;
    const dot = a.reduce((sum, value, i) => sum + value * b[i], 0);
    return Math.max(-1, Math.min(1, dot));
  }));
}

async function initialize() {
  const response = await fetch("/api/curvas");
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  const { source, demo, dates, rates_pct: rates, maturities_months: maturities } = await response.json();
  const sampleDate = dates.at(-1);
  const latest = rates.at(-1);
  const previous = rates.at(-2);
  const oneYear = maturities.indexOf(12);
  const fiveYears = maturities.indexOf(60);
  const slope = latest[fiveYears] - latest[oneYear];
  element("source").textContent = demo ? "Dados simulados" : source;
  element("source").hidden = false;
  element("one-value").textContent = `${number(latest[oneYear])}%`;
  element("five-value").textContent = `${number(latest[fiveYears])}%`;
  element("slope-value").textContent = `${basisPoints(slope * 100)} pb`;
  for (const [id, index] of [["one", oneYear], ["five", fiveYears]]) {
    element(`${id}-detail`).textContent = `${basisPoints((latest[index] - previous[index]) * 100)} pb desde ${displayDate(dates.at(-2))}`;
  }
  element("slope-detail").textContent = `Em ${displayDate(sampleDate)}`;
  element("method").textContent = demo
    ? "Fonte: simulação Nelson–Siegel com parâmetros variáveis no tempo. As taxas são ilustrativas."
    : "Fonte: CSV fornecido localmente. Cada linha representa uma taxa nominal anualizada em um prazo constante.";
  for (const id of ["current", "previous"]) {
    element(id).replaceChildren(...dates.slice().reverse().map((date) => new Option(displayDate(date), date)));
  }
  element("previous").selectedIndex = Math.min(3, dates.length - 1);

  const history = element("history");
  const status = element("status");
  const rateMin = rates.reduce((min, row) => Math.min(min, ...row), Infinity);
  const rateMax = rates.reduce((max, row) => Math.max(max, ...row), -Infinity);
  const years = maturities.map((months) => months / 12);
  const maturityAxis = { ...axis, title: "Prazo", ticksuffix: "a" };
  const rateAxis = { ...axis, title: "Taxa (% a.a.)" };
  let mode = "surface";
  let disposeCanvas;

  async function drawHistory() {
    disposeCanvas?.();
    disposeCanvas = undefined;
    const visible = Number(element("range").value) || dates.length;
    const selectedDates = dates.slice(-visible);
    const selectedRates = rates.slice(-visible);
    const scale = { title: "% a.a.", thickness: 11, len: .74, tickformat: ".1f" };
    const common = { x: years, y: selectedDates, z: selectedRates, colorscale: colorScale, colorbar: scale,
      hovertemplate: "%{y|%d/%m/%Y}<br>%{x:g} anos<br>%{z:.2f}% a.a.<extra></extra>" };
    // A numeric date axis keeps time gaps proportional, including irregular CSV samples.
    if (mode === "surface") {
      const gl = document.createElement("canvas").getContext("webgl");
      if (!gl) {
        disposeCanvas = drawCanvasSurface(history, selectedDates, years, selectedRates, rateMin, rateMax);
        status.textContent = "Arraste a superfície para girar ou use as setas do teclado.";
        return;
      }
      gl.getExtension("WEBGL_lose_context")?.loseContext();
      const dateOffsets = selectedDates.map((date) => Date.parse(date) / 86400000);
      const tickIndices = selectedDates.map((_, i) => i).filter((i) => i % Math.ceil(selectedDates.length / 5) === 0);
      await Plotly.react(history, [{
        ...common, type: "surface", y: dateOffsets, customdata: selectedDates.map((date) => years.map(() => displayDate(date))),
        hovertemplate: "%{customdata}<br>%{x:g} anos<br>%{z:.2f}% a.a.<extra></extra>",
        cmin: rateMin, cmax: rateMax === rateMin ? rateMax + .01 : rateMax,
      }], { ...layout, margin: { l: 0, r: 12, t: 6, b: 0 }, uirevision: "surface",
        scene: { xaxis: maturityAxis, yaxis: { ...axis, title: "Data", tickvals: tickIndices.map((i) => dateOffsets[i]),
          ticktext: tickIndices.map((i) => displayDate(selectedDates[i])) }, zaxis: rateAxis,
          aspectmode: "manual", aspectratio: { x: 1.4, y: 1.25, z: .82 },
          camera: { eye: { x: 1.5, y: -1.6, z: 1.05 } } },
      }, config);
    } else {
      await Plotly.react(history, [{
        ...common, type: "heatmap", zmin: rateMin, zmax: rateMax === rateMin ? rateMax + .01 : rateMax,
      }], { ...layout, xaxis: maturityAxis, yaxis: { ...axis, type: "date", tickformat: "%m/%Y", title: "Data" } }, config);
    }
  }

  async function changeHistory(nextMode = mode) {
    mode = nextMode;
    status.textContent = "";
    try {
      await drawHistory();
    } catch (error) {
      if (mode !== "surface") throw error;
      const visible = Number(element("range").value) || dates.length;
      disposeCanvas = drawCanvasSurface(history, dates.slice(-visible), years, rates.slice(-visible), rateMin, rateMax);
      status.textContent = "Arraste a superfície para girar ou use as setas do teclado.";
    }
    for (const id of ["surface", "heatmap"]) element(id).setAttribute("aria-pressed", String(id === mode));
  }

  async function drawComparison() {
    const current = element("current").value;
    const previous = element("previous").value;
    const currentRates = rates[dates.indexOf(current)];
    const previousRates = rates[dates.indexOf(previous)];
    const rows = maturities.map((maturity, i) => {
      const row = document.createElement("tr");
      const heading = document.createElement("th");
      heading.scope = "row";
      heading.textContent = maturityLabel(maturity);
      row.append(heading);
      for (const value of [number(currentRates[i]), number(previousRates[i]), basisPoints((currentRates[i] - previousRates[i]) * 100)]) {
        row.insertCell().textContent = value;
      }
      return row;
    });
    element("rates").replaceChildren(...rows);
    element("table-current").textContent = `${displayDate(current)} (%)`;
    element("table-previous").textContent = `${displayDate(previous)} (%)`;
    const trace = (date, values, color, dash) => ({
      type: "scatter", mode: "lines+markers", x: years, y: values, name: displayDate(date),
      line: { color, width: 3, dash }, hovertemplate: "%{x:g} anos<br>%{y:.2f}% a.a.",
    });
    await Plotly.react(element("comparison"), [
      trace(previous, previousRates, "#91adfe", "dash"),
      trace(current, currentRates, "#b988f0", "solid"),
    ], { ...layout, xaxis: maturityAxis, yaxis: rateAxis, legend: { orientation: "h", y: -.28 }, margin: { ...layout.margin, b: 85 } }, config);
  }

  async function drawCorrelation() {
    const chart = element("correlation");
    const message = element("correlation-status");
    const visible = Number(element("range").value) || dates.length;
    const selected = rates.slice(-visible);
    const changes = element("correlation-mode").value === "changes";
    const sample = changes
      ? selected.slice(1).map((row, i) => row.map((value, j) => value - selected[i][j]))
      : selected;
    if (sample.length < 2) {
      chart.hidden = true;
      message.textContent = "São necessárias ao menos duas observações da série selecionada para calcular a correlação.";
      return;
    }
    const matrix = correlationMatrix(sample, maturities.length);
    if (matrix.every((row) => row.every((value) => value === null))) {
      chart.hidden = true;
      message.textContent = "A correlação é indefinida porque as séries selecionadas não variam.";
      return;
    }
    const description = changes ? "variações entre observações consecutivas" : "observações em nível";
    const missing = matrix.some((row) => row.includes(null)) ? " Células vazias indicam séries sem variância." : "";
    message.textContent = `${sample.length} ${description}, de ${displayDate(dates.at(-selected.length + Number(changes)))} a ${displayDate(dates.at(-1))}.${missing}`;
    chart.hidden = false;
    const labels = maturities.map(maturityLabel);
    const tickStep = Math.max(1, Math.ceil(labels.length / (chart.clientWidth < 500 ? 8 : 16)));
    const ticks = labels.filter((_, i) => i % tickStep === 0);
    await Plotly.react(chart, [{
      type: "heatmap", x: labels, y: labels, z: matrix, zmin: -1, zmax: 1, hoverongaps: false,
      colorscale: [[0, "#f08b62"], [.5, "#27364b"], [1, "#b988f0"]],
      xgap: 1, ygap: 1,
      colorbar: { title: "Pearson", tickvals: [-1, -.5, 0, .5, 1], thickness: 11, len: .8 },
      hovertemplate: "%{x} × %{y}<br>Pearson: %{z:.2f}<extra></extra>",
    }], { ...layout, xaxis: { ...axis, type: "category", tickvals: ticks, title: "Prazo" },
      yaxis: { ...axis, type: "category", tickvals: ticks, autorange: "reversed", title: "Prazo" },
    }, config);
  }

  function updateCorrelation() {
    return drawCorrelation().catch((error) => {
      console.error(error);
      element("correlation").hidden = true;
      element("correlation-status").textContent = "Falha ao desenhar a matriz de correlação.";
    });
  }

  async function initializeAnalytics() {
    const response = await fetch("/api/analise");
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const analysis = await response.json();
    const dateSelect = element("analytics-date");
    const controls = ["scenario-level", "scenario-slope", "scenario-curvature"];
    const dateRows = analysis.series.slice().reverse();
    dateSelect.replaceChildren(...dateRows.map(({ date }) => new Option(displayDate(date), date)));

    const shockValue = (id) => Number(element(id).value);
    const shockLabel = (value) => `${value > 0 ? "+" : ""}${value} pb`;
    const updateShockLabels = () => {
      for (const [input, output] of [["scenario-level", "scenario-level-output"], ["scenario-slope", "scenario-slope-output"], ["scenario-curvature", "scenario-curvature-output"]]) {
        element(output).textContent = shockLabel(shockValue(input));
      }
    };
    const selectedRow = () => analysis.series.find(({ date }) => date === dateSelect.value);
    const drawAnalytics = async () => {
      updateShockLabels();
      const row = selectedRow();
      if (!row) return;
      const params = new URLSearchParams({
        date: row.date,
        level_bp: String(shockValue("scenario-level")),
        slope_bp: String(shockValue("scenario-slope")),
        curvature_bp: String(shockValue("scenario-curvature")),
      });
      const scenarioResponse = await fetch(`/api/analise/cenario?${params}`);
      const scenario = await scenarioResponse.json();
      if (!scenarioResponse.ok) throw new Error(scenario.message || `HTTP ${scenarioResponse.status}`);
      const factors = scenario.scenario_factors;
      element("analytics-level-value").textContent = `${number(factors.level_pct)}%`;
      element("analytics-slope-value").textContent = `${number(factors.slope_pct)} p.p.`;
      element("analytics-curvature-value").textContent = factors.curvature_pct == null
        ? "Indisponível"
        : `${number(factors.curvature_pct)} p.p.`;
      element("analytics-level-detail").textContent = `Base: ${number(scenario.base_factors.level_pct)}%`;
      element("analytics-slope-detail").textContent = `Base: ${number(scenario.base_factors.slope_pct)} p.p.`;
      element("analytics-curvature-detail").textContent = `Base: ${scenario.base_factors.curvature_pct == null ? "indisponível" : `${number(scenario.base_factors.curvature_pct)} p.p.`}`;
      element("analytics-status").textContent = `Data ${displayDate(row.date)} · cenário em memória`;
      const forwardByStart = new Map(scenario.forwards.map((forward) => [forward.start_months, forward.rate_pct]));
      const rows = scenario.maturities_months.map((maturity, index) => {
        const rowElement = document.createElement("tr");
        const values = [maturityLabel(maturity), number(scenario.base_rates_pct[index]), number(scenario.scenario_rates_pct[index]),
          forwardByStart.has(maturity) ? number(forwardByStart.get(maturity)) : "—"];
        rowElement.append(...values.map((value, valueIndex) => {
          const cell = valueIndex === 0 ? document.createElement("th") : document.createElement("td");
          if (valueIndex === 0) cell.scope = "row";
          cell.textContent = value;
          return cell;
        }));
        return rowElement;
      });
      element("analytics-rates").replaceChildren(...rows);
      await Plotly.react(element("analytics-chart"), [
        { x: scenario.maturities_months.map(maturityLabel), y: scenario.base_rates_pct, mode: "lines+markers", name: "Base", line: { color: "#91adfe" } },
        { x: scenario.maturities_months.map(maturityLabel), y: scenario.scenario_rates_pct, mode: "lines+markers", name: "Cenário", line: { color: "#b988f0" } },
      ], { ...layout, xaxis: { ...axis, title: "Prazo" }, yaxis: rateAxis, legend: { orientation: "h", y: -.28 }, margin: { ...layout.margin, b: 85 } }, config);
    };
    dateSelect.addEventListener("change", () => drawAnalytics().catch(reportAnalyticsError));
    for (const id of controls) element(id).addEventListener("input", () => drawAnalytics().catch(reportAnalyticsError));
    dateSelect.disabled = false;
    for (const id of controls) element(id).disabled = false;
    await drawAnalytics();
  }

  const reportAnalyticsError = (error) => {
    console.error(error);
    element("analytics-status").textContent = "Falha ao carregar a análise da curva.";
  };

  const reportChartError = (error) => {
    console.error(error);
    status.textContent = "Falha ao desenhar o gráfico. Recarregue a página para tentar novamente.";
  };
  const comparison = drawComparison().catch(reportChartError);
  const analytics = initializeAnalytics().catch(reportAnalyticsError);
  for (const id of ["current", "previous"]) {
    element(id).addEventListener("change", () => drawComparison().catch(reportChartError));
    element(id).disabled = false;
  }
  element("range").addEventListener("change", () => {
    changeHistory().catch(reportChartError);
    updateCorrelation();
  });
  element("correlation-mode").addEventListener("change", updateCorrelation);
  for (const id of ["surface", "heatmap"]) {
    element(id).addEventListener("click", () => changeHistory(id).catch(reportChartError));
  }
  await Promise.all([comparison, analytics, changeHistory().catch(reportChartError), updateCorrelation()]);
  for (const id of ["range", "surface", "heatmap", "correlation-mode"]) element(id).disabled = false;
}

initialize().catch((error) => {
  console.error(error);
  element("status").textContent = "Falha ao carregar as curvas. Recarregue a página para tentar novamente.";
  element("correlation-status").textContent = "Não foi possível carregar as observações.";
});
