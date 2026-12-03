"use strict";

const element = (id) => document.getElementById(id);
const format = new Intl.NumberFormat("pt-BR", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
const decimal = (value) => format.format(value);

async function initialize() {
  const response = await fetch("/api/espacial");
  if (!response.ok) throw new Error(`HTTP ${response.status}`);
  const { side, observed, models } = await response.json();
  const modelSelect = element("spatial-model");
  const variableSelect = element("spatial-variable");
  const originSelect = element("spatial-origin");
  modelSelect.replaceChildren(...models.map((model, i) => new Option(model.name, i)));
  variableSelect.replaceChildren(...models[0].variables.map((variable, i) => new Option(variable.name, i)));
  originSelect.replaceChildren(...observed.map((_, i) => new Option(`Região ${i + 1}`, i)));
  originSelect.value = Math.floor(side / 2) * side + Math.floor(side / 2);
  element("spatial-results").hidden = false;

  async function render() {
    const model = models[Number(modelSelect.value)];
    const variable = model.variables[Number(variableSelect.value)];
    const origin = Number(originSelect.value);
    for (const key of ["direct", "indirect", "total"]) {
      element(`${key}-value`).textContent = `${decimal(variable[key])} p.p.`;
    }
    element("spatial-fit").textContent = `Coeficiente espacial ρ = ${decimal(model.rho)} · AIC = ${decimal(model.aic)}`;

    const rows = Array.from({ length: side }, (_, row) => variable.matrix.slice(row * side, (row + 1) * side));
    const impacts = rows.map((row) => row.map((values) => values[origin]));
    const labels = impacts.map((row, i) => row.map((value, j) => {
      const region = i * side + j;
      return [`Região ${region + 1}`, decimal(value), decimal(observed[region])];
    }));
    const bound = Math.max(.01, ...variable.matrix.flat().map(Math.abs));
    const position = [origin % side, Math.floor(origin / side)];
    await Plotly.react(element("spatial-map"), [{
      type: "heatmap", z: impacts, customdata: labels, zmin: -bound, zmax: bound,
      colorscale: [[0, "#f08b62"], [.5, "#26354a"], [1, "#b988f0"]],
      xgap: 3, ygap: 3, colorbar: { title: "p.p.", thickness: 11, len: .82 },
      hovertemplate: "%{customdata[0]}<br>Impacto: %{customdata[1]} p.p.<br>Emprego simulado: %{customdata[2]}%<extra></extra>",
    }], {
      paper_bgcolor: "#101a29", plot_bgcolor: "#101a29", font: { color: "#d1ddeb", family: "system-ui, sans-serif" },
      margin: { l: 14, r: 30, t: 10, b: 12 },
      xaxis: { visible: false, fixedrange: true, constrain: "domain" },
      yaxis: { visible: false, fixedrange: true, autorange: "reversed", scaleanchor: "x", scaleratio: 1, constrain: "domain" },
      shapes: [{ type: "rect", x0: position[0] - .49, x1: position[0] + .49, y0: position[1] - .49, y1: position[1] + .49,
        line: { color: "#edf4ff", width: 2 } }],
    }, { responsive: true, displayModeBar: false });
    const own = variable.matrix[origin][origin];
    const spillover = variable.matrix.reduce((sum, row) => sum + row[origin], 0) - own;
    element("spatial-response").textContent =
      `Região ${origin + 1} · Impacto local de ${decimal(own)} p.p. · Impacto somado nas demais regiões de ${decimal(spillover)} p.p.`;
  }

  await render();
  element("spatial-status").textContent = "";
  for (const control of [modelSelect, variableSelect, originSelect]) {
    control.addEventListener("change", () => render().catch(reportError));
  }
}

function reportError(error) {
  console.error(error);
  element("spatial-status").textContent = "Não foi possível exibir os resultados dos modelos espaciais.";
}

initialize().catch(reportError);
