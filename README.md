<div align="center">

# 🦀 RustYield

**Carteira de investimentos web em Rust: acompanhe quanto investiu, quanto vale hoje e qual é o resultado, sem planilhas.**

[![CI](https://github.com/Gtvnv/RustYield/actions/workflows/ci.yml/badge.svg)](https://github.com/Gtvnv/RustYield/actions/workflows/ci.yml)
![Rust 1.89+](https://img.shields.io/badge/Rust-1.89%2B-orange?logo=rust)
![PostgreSQL 16](https://img.shields.io/badge/PostgreSQL-16-336791?logo=postgresql&logoColor=white)
![Axum](https://img.shields.io/badge/Axum-0.8-5b5bd6)

</div>

## 📑 Índice

- [Início rápido](#-início-rápido)
- [Visão geral](#-visão-geral)
- [Tecnologias](#-tecnologias)
- [Arquitetura](#-arquitetura)
- [Estrutura de pastas](#-estrutura-de-pastas)
- [Como executar](#-como-executar)
- [Variáveis de ambiente](#-variáveis-de-ambiente)
- [Rotas](#-rotas)
- [Melhorias implementadas](#-melhorias-implementadas)
- [Segurança](#-segurança)
- [Testes](#-testes)
- [Integração contínua](#-integração-contínua)
- [Aprendizados](#-aprendizados)
- [Solução de problemas](#-solução-de-problemas)

## 🚀 Início rápido

**Com Docker** (aplicação e banco em contêineres):

```bash
docker compose --profile app up --build
```

Acesse <http://localhost:3000>. O perfil `app` usa valores fixos de desenvolvimento (incluindo um `JWT_SECRET` fictício); não os use fora do ambiente local.

**Localmente** (banco no Docker, aplicação via `cargo`):

```bash
cp .env.example .env     # troque o JWT_SECRET (mínimo de 32 caracteres)
docker compose up -d
cargo run
```

Sem sessão, você é redirecionado para `/login`; crie uma conta em `/cadastro`. Detalhes na seção [Como executar](#-como-executar).

## 📊 Visão geral

RustYield é uma aplicação web de carteira de investimentos escrita em Rust. Ela resolve o problema de acompanhar, em um só lugar, quanto foi investido, quanto a carteira vale hoje e qual é o resultado, sem planilhas.

Cada usuário se cadastra, entra com nome de usuário e senha e passa a ter uma carteira própria. Na carteira é possível cadastrar, editar, listar e excluir ativos (ações, FIIs, renda fixa, cripto, ETFs e outros), informando tipo, quantidade, preço médio, valor unitário atual e data de aquisição.

O dashboard mostra o valor total investido, o valor total atual, o resultado (em reais e em percentual) e a distribuição por tipo de ativo, com filtro por tipo, ordenação e paginação (20 ativos por página). A carteira pode ser exportada em CSV. Valores são exibidos no padrão brasileiro (`R$ 1.234,56`) e os campos numéricos aceitam vírgula ou ponto como separador decimal.

## 🧰 Tecnologias

As versões abaixo são as faixas declaradas em `Cargo.toml`.

| Área | Tecnologia | Uso |
| --- | --- | --- |
| Linguagem | Rust, edição 2021 (mínimo 1.89) | Toda a aplicação |
| Web | [Axum](https://crates.io/crates/axum) 0.8 | Servidor HTTP e rotas |
| Web | axum-extra 0.12 (`cookie-signed`) | Cookies assinados |
| Páginas | [Askama](https://crates.io/crates/askama) 0.15 | HTML renderizado no servidor (`templates/`) |
| Banco | [SQLx](https://crates.io/crates/sqlx) 0.8 + PostgreSQL 16 | Acesso a dados e migrações (imagem `postgres:16`) |
| Sessão | jsonwebtoken 10 (backend `rust_crypto`) | Emissão e verificação do JWT de sessão (HS256) |
| Senhas | password-auth 1.0 | Hash de senha com salt aleatório |
| Segurança | hmac 0.12, sha2 0.10 | Token CSRF e derivação da chave dos cookies |
| Runtime | Tokio 1 | Execução assíncrona |
| Números | rust_decimal 1 | Aritmética decimal exata para valores e quantidades |
| Utilitários | chrono 0.4, uuid 1, serde 1 | Datas, identificadores e (de)serialização |
| Configuração | dotenvy 0.15 | Carrega o `.env` na inicialização |
| Erros e logs | thiserror 2.0, tracing 0.1, tracing-subscriber 0.3 | Tipos de erro e logs |
| Testes | proptest 1, tower 0.5 | Testes de propriedade e chamadas ao router sem rede |

## 🏗️ Arquitetura

As rotas recebem as requisições, aplicam validação e autenticação, usam os cálculos financeiros e acessam o banco por meio de um trait de repositório (`Repositorio`), implementado sobre o PostgreSQL por `RepositorioPg`.

```mermaid
flowchart LR
    Cliente([Navegador]) --> Routes["routes<br/>auth · ativos · valor_atual · dashboard · exportar"]
    Routes --> Auth["auth<br/>JWT, senha, CSRF"]
    Routes --> Validation["validation<br/>ativo · usuário · money"]
    Routes --> Finance["finance<br/>totais, filtro, ordenação, paginação"]
    Routes --> Repo["repository<br/>trait Repositorio"]
    Repo --> PG[(PostgreSQL)]
```

## 🗂️ Estrutura de pastas

```text
.
├── .github/workflows/ci.yml   # integração contínua
├── migrations/                # migrações SQL (aplicadas na inicialização)
├── src/
│   ├── main.rs                # ponto de entrada
│   ├── lib.rs                 # declaração dos módulos
│   ├── app.rs                 # Router, estado, cabeçalhos de segurança e limite de corpo
│   ├── config.rs              # leitura e validação das variáveis de ambiente
│   ├── error.rs               # tipos de erro
│   ├── models.rs              # modelos de domínio
│   ├── ratelimit.rs           # limite de tentativas de login
│   ├── auth/                  # JWT, senha, sessão e CSRF
│   ├── finance/               # totais, resultados, filtro, ordenação e paginação
│   ├── validation/            # validação de ativo, usuário e valores monetários
│   ├── repository/            # trait Repositorio e implementação PostgreSQL
│   └── routes/                # auth, ativos, valor_atual, dashboard, exportar
├── templates/                 # páginas Askama e estilo.css
├── tests/                     # testes unitários, de propriedade e de integração
├── Dockerfile
├── docker-compose.yml
└── .env.example
```

## ▶️ Como executar

### Pré-requisitos

- Rust (cargo) 1.89 ou superior (`rust-version` do `Cargo.toml`).
- Docker com o plugin Compose v2 (comando `docker compose`), para o PostgreSQL e para a execução em contêiner.
- Git.
- Somente no Windows: veja a [nota de ambiente Windows](#nota-de-ambiente-windows).

### Execução local

1. **Crie o arquivo de ambiente** a partir do exemplo `.env.example`:

   ```bash
   cp .env.example .env
   ```

   Troque `JWT_SECRET` por um segredo aleatório de **no mínimo 32 caracteres** (por exemplo, `openssl rand -hex 32`). O valor de exemplo do arquivo é rejeitado na inicialização. O `.env` está no `.gitignore` e não deve ser versionado.

   A aplicação carrega o `.env` do diretório atual automaticamente (via `dotenvy`). Variáveis já definidas no ambiente do processo têm precedência sobre as do arquivo, então não é preciso exportá-las manualmente.

2. **Suba o banco** PostgreSQL com Docker:

   ```bash
   docker compose up -d
   ```

   Isso inicia o contêiner `rustyield-db` na porta `5432`, com usuário, senha e banco `rustyield`, compatível com a `DATABASE_URL` do `.env.example`. O serviço `app` do Compose fica em um perfil separado e não sobe neste comando.

3. **Aplique as migrações.** A aplicação executa as migrações de `migrations/` automaticamente ao iniciar, então este passo é opcional. Para aplicá-las manualmente, instale a CLI e rode:

   ```bash
   cargo install sqlx-cli --no-default-features --features postgres,rustls
   sqlx migrate run
   ```

4. **Inicie o servidor**:

   ```bash
   cargo run
   ```

   O servidor escuta em todas as interfaces na porta definida em `PORT` (valor do exemplo: `3000`). Acesse <http://localhost:3000>. Sem sessão, você é redirecionado para `/login`; crie uma conta em `/cadastro`. Ctrl+C (ou SIGTERM, em Unix) encerra o servidor de forma graciosa: ele deixa de aceitar conexões e conclui as requisições em andamento.

### Executar tudo com Docker

O `docker-compose.yml` também define o serviço `app`, construído a partir do `Dockerfile` (build em duas etapas, execução com usuário sem privilégios e `HEALTHCHECK` em `/health`). Ele fica no perfil `app`:

```bash
docker compose --profile app up --build
```

A aplicação fica em <http://localhost:3000>. O serviço usa valores fixos de desenvolvimento, incluindo um `JWT_SECRET` fictício. Não os utilize fora do ambiente local. Para servir atrás de HTTPS, defina `COOKIE_SECURE=true` no ambiente antes de subir.

Para remover tudo ao final:

```bash
docker compose --profile app down -v
```

<details>
<summary>✅ O que foi validado na execução em contêiner</summary>

<br>

Esse fluxo foi validado em contêiner: `app` e `db` ficam `healthy`; `GET /health` responde 200 `ok`, `/login` responde 200 e `/` sem sessão responde 303 para `/login`; as respostas trazem `Content-Security-Policy`, `X-Frame-Options`, `X-Content-Type-Options` e `Referrer-Policy`; o processo roda como usuário não root (`uid=10001`); e cadastro, login, criação de ativo, Dashboard e `/exportar.csv` funcionam contra o banco do compose (as migrações são aplicadas na inicialização).

</details>

## ⚙️ Variáveis de ambiente

Definidas em `.env` (modelo em `.env.example`) ou no ambiente do processo.

| Variável | Obrigatória | Padrão | Descrição |
| --- | --- | --- | --- |
| `DATABASE_URL` | Sim | nenhum (o `.env.example` aponta para `localhost:5432/rustyield`) | URL de conexão com o PostgreSQL. |
| `JWT_SECRET` | Sim | nenhum | Segredo de assinatura da sessão. Mínimo de 32 caracteres e diferente do valor de exemplo; caso contrário, a aplicação não inicia. |
| `PORT` | Sim | nenhum (o `.env.example` usa `3000`) | Porta HTTP, inteiro entre 1 e 65535. |
| `COOKIE_SECURE` | Não | `false` | `true` adiciona `Secure` ao cookie de sessão (use atrás de HTTPS). Aceita apenas `true` ou `false`. |

Variável ausente ou inválida encerra o processo com código diferente de zero e uma mensagem com o nome da variável.

## 🛣️ Rotas

| Rota | Método | Descrição |
| --- | --- | --- |
| `/` | GET | Dashboard (filtro, ordenação e página por parâmetros de consulta) |
| `/cadastro` | GET, POST | Cadastro de usuário |
| `/login` | GET, POST | Login |
| `/logout` | POST | Logout |
| `/ativos/novo` | GET | Formulário de novo ativo |
| `/ativos` | POST | Cadastra ativo |
| `/ativos/{id}/editar` | GET | Formulário de edição |
| `/ativos/{id}` | POST | Atualiza ativo |
| `/ativos/{id}/excluir` | GET | Página de confirmação de exclusão |
| `/ativos/{id}/excluir` | POST | Exclui ativo |
| `/ativos/{id}/valor-atual` | GET, POST | Edição rápida do valor unitário atual |
| `/exportar.csv` | GET | Exporta a carteira em CSV (respeita o tipo e a ordem do dashboard) |
| `/health` | GET | Verificação de funcionamento (responde `ok`, sem consultar o banco) |
| `/static/estilo.css` | GET | Folha de estilo |

Rotas de ativos, `/exportar.csv` e o dashboard exigem sessão; sem ela, o visitante é redirecionado para `/login`.

## ✨ Melhorias implementadas

- **Dados completos por ativo.** Cada ativo guarda tipo, quantidade, preço médio, valor unitário atual e data de aquisição. Uma migração adiciona esses campos aos ativos existentes com valores padrão.
- **Valores decimais exatos.** Dinheiro e quantidades usam `rust_decimal` e colunas decimais no banco, sem ponto flutuante. O arredondamento a 2 casas acontece somente na apresentação.
- **Dashboard com totais.** Mostra valor investido, valor atual, resultado em reais e em percentual e a participação de cada tipo de ativo. Resultado negativo usa cor e sinal distintos, e carteira vazia não gera divisão por zero.
- **Filtro, ordenação e paginação.** A lista aceita filtro por tipo e ordenação por nome, valor da posição ou resultado percentual, em páginas de 20 ativos. Parâmetros inválidos (tipo, ordem ou página) são ignorados com aviso, e uma página além do total mostra a última página válida.
- **Formulários de cadastro e edição.** Os erros de todos os campos aparecem juntos e os valores digitados são preservados. A validação roda sempre no servidor, inclusive para nome duplicado na mesma carteira.
- **Exclusão com confirmação, sem JavaScript.** O botão de excluir abre uma página de confirmação (`GET /ativos/{id}/excluir`); a exclusão só ocorre no `POST` dessa página.
- **Edição rápida do valor atual.** `/ativos/{id}/valor-atual` altera somente o valor unitário atual. Deixar o campo vazio marca o valor como indisponível.
- **Exportação CSV.** `/exportar.csv` baixa o arquivo `rustyield-carteira.csv` com os ativos do usuário, respeitando o filtro e a ordem do dashboard. Nomes que começam com `=`, `+`, `-`, `@`, tabulação ou retorno de carro recebem um apóstrofo à frente, para que planilhas não os interpretem como fórmula.
- **Números no padrão brasileiro.** Um parser aceita vírgula ou ponto e rejeita formatos ambíguos como `1.234,56`. Um formatador exibe `R$ 1.234,50`, e o ciclo formatar e interpretar é coberto por testes de propriedade.
- **Isolamento entre usuários.** Todas as consultas de ativos filtram pelo usuário da sessão. Acessar o ativo de outra pessoa retorna o mesmo 404 de um ativo inexistente.
- **Proteção CSRF nas rotas de ativos.** Criação, edição, exclusão e edição do valor atual exigem um token ligado à sessão (veja [Segurança](#-segurança)).
- **Limite de tentativas de login.** Veja [Segurança](#-segurança).
- **Cabeçalhos de segurança e limite de corpo.** Toda resposta leva CSP e outros cabeçalhos; corpos acima de 64 KiB recebem 413.
- **Falha rápida na configuração.** Variável ausente, porta inválida, `JWT_SECRET` curto ou igual ao exemplo, e `COOKIE_SECURE` inválido encerram o processo com código diferente de zero e uma mensagem com o nome da variável.
- **Falha de persistência explícita.** Se o banco falhar ao salvar na criação, na edição ou na edição rápida do valor atual, o formulário volta preenchido com status `503` e uma mensagem genérica, sem expor detalhes do erro.
- **Operação.** `GET /health` para verificações de saúde, encerramento gracioso e execução em Docker (veja [Como executar](#-como-executar)).
- **Dependências sem código nativo.** O JWT usa `jsonwebtoken` com o backend `rust_crypto`, o que dispensa CMake, NASM e LLVM no Windows.
- **Suíte de testes ampliada.** Testes unitários, de propriedade e de integração contra um PostgreSQL real. Os testes de integração são serializados por um advisory lock do PostgreSQL, então execuções simultâneas contra o mesmo banco não se atropelam.

## 🔒 Segurança

- **Sessão.** JWT HS256 assinado com `JWT_SECRET`, válido por 24 horas, guardado em cookie assinado com `HttpOnly`, `SameSite=Lax`, `Path=/` e `Max-Age` de 24 horas. Com `COOKIE_SECURE=true`, o cookie também recebe `Secure` (use atrás de HTTPS). O padrão é `false`, para funcionar em `http://localhost`.
- **Segredo.** `JWT_SECRET` deve ter no mínimo 32 caracteres e não pode ser o valor de exemplo do `.env.example`; caso contrário, a aplicação não inicia.
- **Senhas.** Gravadas apenas como hash com salt aleatório. Quando o usuário não existe, o login verifica um hash fictício, para que o tempo de resposta não revele o nome.
- **SQL.** Consultas parametrizadas com SQLx.
- **Cabeçalhos de segurança.** Toda resposta (inclusive 404 e erros) leva `Content-Security-Policy` (`default-src 'self'`, `script-src 'self'`, `style-src 'self'`, `object-src 'none'`, `frame-ancestors 'none'`, entre outras diretivas, sem `unsafe-inline`), `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff` e `Referrer-Policy: same-origin`.
- **Limite de corpo.** Requisições com corpo acima de 64 KiB são rejeitadas com `413`.
- **CSV.** Nomes de ativos são neutralizados contra injeção de fórmula na exportação.

<details>
<summary>🛡️ Detalhes de CSRF</summary>

<br>

O token é o HMAC-SHA256 de `sub` e `iat` do JWT da sessão, usando `JWT_SECRET` como chave, codificado em hexadecimal (64 caracteres). Ele é enviado em um campo oculto `csrf_token` e **validado somente nas rotas de ativos**: criar, editar, excluir e alterar o valor atual. No envio, o servidor recalcula o token a partir da sessão e o compara em tempo constante. Token ausente ou diferente resulta em `403`, sem alterar dados, e o evento é registrado no log.

**Cadastro, login e logout não validam token.** No cadastro e no login não há sessão autenticada a proteger, e o cookie de sessão é `SameSite=Lax`, o que impede o navegador de enviá-lo em requisições `POST` iniciadas por outros sites. O logout também não valida token; o pior efeito de um logout forçado é pedir novo login.

</details>

<details>
<summary>🚦 Limite de tentativas de login e limitações conhecidas</summary>

<br>

Após 5 falhas para o mesmo nome de usuário em 15 minutos, novas tentativas recebem `429` com mensagem genérica, mesmo com a senha correta, até a janela esvaziar. Um login bem-sucedido zera o contador. A resposta é a mesma para nomes existentes e inexistentes. Limitações conhecidas:

- o controle é **por nome de usuário, não por IP**: não impede que um mesmo cliente teste muitos nomes diferentes;
- por isso, um terceiro que conheça um nome de usuário pode bloqueá-lo por até 15 minutos errando a senha de propósito;
- o estado fica em memória do processo e é perdido ao reiniciar.

</details>

## 🧪 Testes

```bash
cargo test
```

Pré-requisitos:

- Um PostgreSQL de teste em execução e a variável `TEST_DATABASE_URL` definida. Se `TEST_DATABASE_URL` não existir, os testes usam `DATABASE_URL`.
- Os testes de integração aplicam as migrações e **apagam os dados das tabelas** antes de rodar. Use um banco separado do de desenvolvimento. Com o Compose deste projeto:

  ```bash
  docker compose up -d
  docker compose exec db createdb -U rustyield rustyield_test
  ```

  ```bash
  # Linux/macOS (bash)
  export TEST_DATABASE_URL=postgres://rustyield:rustyield_dev_password@localhost:5432/rustyield_test
  ```

  ```powershell
  # Windows (PowerShell)
  $env:TEST_DATABASE_URL = "postgres://rustyield:rustyield_dev_password@localhost:5432/rustyield_test"
  ```

Os testes de integração disputam o mesmo banco, então cada um segura um advisory lock do PostgreSQL enquanto roda. Isso vale entre threads e entre processos: duas execuções de `cargo test` ao mesmo tempo no mesmo banco esperam uma pela outra.

Resultado esperado: todos os testes terminam com `test result: ok.` e `cargo test` encerra com código de saída 0. O esquema do banco de teste é preparado pelos próprios testes.

> ⚠️ **Banco de teste indisponível:** se o PostgreSQL de teste não estiver acessível, os testes de integração **falham** com código de saída diferente de zero e uma mensagem de falha de conexão com o banco. O pool de conexões desiste após 5 segundos (`acquire_timeout`), então a falha aparece em cerca de 5 s por teste, e os testes nunca são reportados como aprovados.

## 🔁 Integração contínua

O workflow `.github/workflows/ci.yml` roda a cada push e pull request, contra um PostgreSQL 16: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` e `cargo test`.

## 💡 Aprendizados

- **Decimais em vez de ponto flutuante.** Usar `rust_decimal` evita erros de arredondamento em somas e percentuais. Aprendi a adiar o arredondamento para a apresentação.
- **Testes de propriedade encontram casos que eu não imaginaria.** Invariantes como "a soma dos totais por tipo é igual ao total atual" e "a ordem dos ativos não altera os totais" foram verificadas com `proptest` em muitos casos gerados.
- **Camada de repositório atrás de um trait.** Isolar o acesso ao banco permitiu testar rotas sem rede e manter os testes de integração para o PostgreSQL real.
- **Autenticação exige cuidado nos detalhes.** Mensagem única para usuário ou senha inválidos, comparação do token CSRF em tempo constante e 404 idêntico para ativo alheio ou inexistente evitam vazar informação.
- **Templates verificados na compilação.** Com o Askama, erro em um campo do template aparece em `cargo build`, não em execução.

## 🩺 Solução de problemas

<details>
<summary>Tabela de sintomas, causas e ações</summary>

<br>

| Sintoma | Causa provável | Ação |
| --- | --- | --- |
| `Erro ao abrir a porta ...` (endereço em uso) | Outro processo já usa a porta de `PORT`. | Altere `PORT` no `.env` ou encerre o outro processo. |
| `Erro ao conectar ao banco de dados` (após ~5 s) | O contêiner do PostgreSQL não está em execução ou `DATABASE_URL` está incorreta. | Rode `docker compose up -d`, confira com `docker compose ps` e revise usuário, senha, host, porta e nome do banco na `DATABASE_URL`. |
| Erros de tabela ou coluna inexistente (por exemplo, `relation "..." does not exist`) | Migrações não aplicadas. | Reinicie com `cargo run` (aplica as migrações ao iniciar) ou rode `sqlx migrate run`. Se a mensagem for `Erro ao executar as migrações`, leia o detalhe impresso. |
| `Erro de configuração: variável de ambiente X ausente ou vazia` | `DATABASE_URL`, `JWT_SECRET` ou `PORT` não está definida nem no ambiente nem no `.env`. | Crie o `.env` a partir do `.env.example`, na pasta de onde executa o `cargo run`. |
| `JWT_SECRET deve ter no mínimo 32 caracteres` ou `não pode usar o valor de exemplo` | Segredo curto ou o placeholder do `.env.example`. | Gere um segredo novo, por exemplo `openssl rand -hex 32`. Se o `.env` estiver correto e o erro persistir, confira se há uma variável `JWT_SECRET` no ambiente do terminal: ela tem precedência sobre o arquivo. |
| `COOKIE_SECURE inválido` | O valor não é `true` nem `false`. | Corrija o valor. |
| `porta inválida` | `PORT` não é um inteiro entre 1 e 65535. | Corrija o valor de `PORT`. |
| Login não funciona em `http://` com `COOKIE_SECURE=true` | O navegador não guarda cookie `Secure` em conexão sem HTTPS. | Use `COOKIE_SECURE=false` em desenvolvimento local ou sirva por HTTPS. |
| `429` no login | 5 falhas para o mesmo nome de usuário nos últimos 15 minutos. | Aguarde a janela passar ou reinicie o servidor. |
| `cargo test` falha com erro de conexão | O banco de teste não está acessível ou `TEST_DATABASE_URL` não aponta para ele. | Suba o banco, crie `rustyield_test` e defina `TEST_DATABASE_URL`, como descrito em [Testes](#-testes). |
| Erro de CSRF (403 "Acesso negado") ao enviar formulário de ativo | Sessão expirada ou formulário aberto antes de um novo login. | Entre novamente e reabra o formulário. |

</details>

<details id="nota-de-ambiente-windows">
<summary>🪟 Nota de ambiente Windows</summary>

<br>

O projeto é Rust puro (o JWT usa `jsonwebtoken` com o backend `rust_crypto`), sem dependências nativas em C. No Windows, basta o toolchain MSVC (`stable-x86_64-pc-windows-msvc`) e o Visual Studio Build Tools com a carga de trabalho "Desenvolvimento para desktop com C++" (linker e SDK do Windows). CMake, NASM e LLVM não são necessários.

</details>
