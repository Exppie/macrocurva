# Macrocurva

MVP em Rust para explorar a curva nominal de juros brasileira. O Axum serve a página renderizada no servidor com Leptos e a API de curvas. Plotly.js desenha a superfície 3D, o mapa de calor e a comparação por data. A biblioteca é servida localmente.

## Executar

```sh
cargo run --locked
```

Abra `http://localhost:3000`. Use `APP_ADDR` para alterar o endereço de escuta. O modo padrão gera 36 curvas mensais ilustrativas com carregamentos de Nelson–Siegel e parâmetros que variam deterministicamente. Não há calibração com cotações de mercado nessa simulação.

## Carregar séries observadas

Prepare um CSV com taxas nominais anualizadas em percentual e prazos constantes em meses. Use ponto decimal, vírgula como separador e datas ISO. O arquivo precisa conter ao menos duas datas, a mesma grade de prazos em todas as datas e os vértices de 12 e 60 meses.

```csv
date,maturity_months,rate_pct
2025-01-02,12,13.10
2025-01-02,60,13.70
2025-02-03,12,13.55
2025-02-03,60,13.80
```

```sh
CURVES_CSV=/caminho/curvas.csv cargo run --locked
```

Para usar DI1, forneça uma curva já convertida para prazos constantes e convenção anual consistente. O aplicativo carrega o arquivo na inicialização e requer reinício para substituir os dados.

`GET /api/curvas` retorna `source`, `demo`, `dates`, `maturities_months` e `rates_pct`. Cada linha da matriz corresponde a uma data e cada coluna corresponde a um prazo.

## Modelos econométricos

A aba **Econometria** usa a última curva disponível de cada mês e requer 18 meses
consecutivos. Os modelos são estimados na inicialização do servidor. Os resultados
também estão disponíveis em `GET /api/modelos`.

- **BVAR(1)** estima em conjunto os níveis das taxas de 1 e 5 anos. Usa um prior
  conjugado matriz-normal/inversa-Wishart centrado em passeio aleatório e 2.000
  simulações posteriores preditivas para os seis meses seguintes. As bandas de
  90% incluem incerteza dos coeficientes, da covariância e das inovações futuras.
- **BHHE** usa um modelo normal hierárquico para a média das variações mensais em
  cada prazo. As médias compartilham uma distribuição de grupo, com priors
  inversa-gama para as variâncias entre prazos e residual. O amostrador de Gibbs
  descarta 500 iterações e conserva 2.000. A verossimilhança assume erros
  independentes condicionais às médias por prazo e uma variância residual comum.
- **TVP-VAR(1)** usa variações mensais das taxas de 1 e 5 anos. Cada equação tem
  intercepto e dois coeficientes defasados que seguem passeios aleatórios. O
  filtro de Kalman usa variâncias de observação fixadas nas primeiras oito
  variações e variâncias fixas para as inovações dos estados. As bandas de 90%
  são condicionais a essas escolhas. Os coeficientes representam associação
  preditiva condicional.

Os intervalos do modelo hierárquico são marginais por prazo e descrevem as
médias, em pontos percentuais. Os intervalos do BVAR descrevem taxas futuras, em
percentual ao ano.
