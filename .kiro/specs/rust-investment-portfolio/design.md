# Design Document

## Overview

RustYield é uma aplicação web fullstack de carteira de investimentos escrita em Rust, construída sobre Axum (roteamento HTTP), Askama (templates HTML server-side), SQLx com PostgreSQL (persistência) e autenticação por sessão com JWT em cookie assinado. A base de referência fornece cadastro/login de usuários e CRUD simples de ativos (nome e valor unitário); este design evolui essa base para suportar dados completos de investimento (tipo, quantidade, preço médio, data de aquisição), cálculo de valor total e resultado da carteira, validações de servidor com mensagens claras, dashboard com filtros e ordenação, e uma suíte de testes unitários, de integração e baseados em propriedades.

O código é recriado no workspace como um novo projeto Cargo e evoluído de forma incremental, mantendo a separação de camadas já usada na referência (rotas, autenticação, modelos, repositório, erros), adicionando módulos dedicados para validação, cálculo financeiro e formatação/interpretação monetária.

**Pilha técnica** (versões herdadas da base de referência, que serão fixadas no `Cargo.toml`):

| Crate | Versão | Papel |
|---|---|---|
| axum | 0.8 | roteamento HTTP, extractors, handlers |
| axum-extra | 0.12 (feature `cookie-signed`) | cookies assinados para a sessão |
| askama | 0.15 (feature `derive`) | templates HTML server-side |
| sqlx | 0.8 (features `macros`, `postgres`, `runtime-tokio`) | acesso a PostgreSQL |
| jsonwebtoken | 10 (backend `rust_crypto`) | emissão e verificação do JWT da sessão |
| password-auth | 1.0 | hash e verificação de senha (Argon2 por padrão) |
| thiserror | 2.0 | tipos de erro da aplicação |
| tracing / tracing-subscriber | 0.1 / 0.3 | logging estruturado |
| tokio | 1.x (features `rt-multi-thread`, `macros`) | runtime assíncrono |
| rust_decimal | a adicionar | valores monetários/quantidades em decimal exato, sem ponto flutuante binário |
| proptest ou quickcheck | a adicionar (dev-dependency) | testes de propriedade |

A escolha de `rust_decimal::Decimal` atende diretamente ao Requirement 4.2 (precisão decimal exata, sem binário de ponto flutuante) e é mapeado para a coluna `NUMERIC` do PostgreSQL via SQLx.

## Architecture

```mermaid
graph TB
    subgraph Cliente
        Browser[Navegador]
    end

    subgraph "RustYield (Axum)"
        Router[Router / Middleware]
        AuthMw[Middleware de Sessão]
        Routes[Handlers de Rotas]
        Validation[Validador]
        Finance[Módulo de Cálculo da Carteira]
        Money[Parser/Formatador Monetário]
        Templates[Templates Askama]
        Repo[Repositório]
        AuthMod[Módulo de Autenticação]
    end

    subgraph Persistência
        PG[(PostgreSQL)]
    end

    Browser -->|HTTP + cookie assinado| Router
    Router --> AuthMw
    AuthMw --> Routes
    Routes --> Validation
    Routes --> Finance
    Validation --> Money
    Finance --> Money
    Routes --> AuthMod
    Routes --> Templates
    Routes --> Repo
    AuthMod --> Repo
    Repo -->|SQLx, queries parametrizadas| PG
    Templates -->|HTML escapado| Browser
```

### Fluxo de requisição autenticada (ex.: editar ativo)

```mermaid
sequenceDiagram
    participant U as Usuário
    participant M as Middleware de Sessão
    participant H as Handler de Rota
    participant V as Validador
    participant R as Repositório
    participant DB as PostgreSQL

    U->>M: POST /ativos/{id} (cookie JWT, form)
    M->>M: Verifica assinatura, expiração e payload do JWT
    alt JWT inválido/expirado/ausente
        M-->>U: Redireciona para /login
    else JWT válido
        M->>H: Requisição com user_id no contexto
        H->>R: Busca ativo por id + user_id
        alt Ativo não pertence ao usuário ou não existe
            R-->>H: Nenhum registro
            H-->>U: 404 "Ativo não encontrado"
        else Ativo encontrado
            H->>V: Valida campos do formulário
            alt Inválido
                V-->>H: Lista de erros por campo
                H-->>U: Formulário reexibido com erros
            else Válido
                H->>R: UPDATE ... WHERE id = $1 AND user_id = $2
                R->>DB: Query parametrizada
                DB-->>R: OK
                R-->>H: Ativo atualizado
                H-->>U: Redireciona para Dashboard com mensagem de sucesso
            end
        end
    end
```

### Organização de módulos

```
src/
  main.rs            # bootstrap, leitura de config, bind do servidor
  config.rs          # leitura e validação das variáveis de ambiente
  app.rs             # construção do Router e middlewares
  error.rs           # AppError (thiserror) e conversão para respostas HTTP
  models.rs          # structs de domínio (Usuario, Ativo, TipoAtivo, etc.)
  auth/
    mod.rs           # emissão/verificação de JWT, hash de senha
    middleware.rs    # extractor/middleware de sessão (Usuario autenticado | Visitante)
  validation/
    mod.rs           # Validador: regras dos Requirements 2, 5, 6, 10
    money.rs         # Parser_Numerico e Formatador_Monetario (Requirement 13)
  finance/
    mod.rs           # cálculo de Valor_Total_Investido, Valor_Total_Atual, Resultado, totais por tipo
  repository/
    mod.rs           # trait Repositorio + implementação SQLx (usuários e ativos)
  routes/
    mod.rs           # registro de rotas
    auth.rs          # cadastro, login, logout
    ativos.rs        # criar, listar, editar, excluir ativo
    dashboard.rs      # dashboard, filtro e ordenação
  templates/ (Askama) # dashboard.html, ativo_form.html, login.html, cadastro.html, erro.html
migrations/
  <timestamp>_init.sql
  <timestamp>_add_investment_fields.sql
```

Essa organização preserva a separação por responsabilidade da base de referência (rotas, auth, modelos, repositório, erros) e acrescenta `validation` e `finance` como módulos puros, isolados de I/O, o que os torna diretamente testáveis por propriedade.

## Components and Interfaces

### Config (`config.rs`)

```rust
pub struct Config {
    pub database_url: String,
    pub jwt_secret: String,
    pub port: u16,
}

impl Config {
    /// Lê DATABASE_URL, JWT_SECRET e PORT do ambiente.
    /// Retorna erro descritivo se alguma estiver ausente/vazia ou se PORT
    /// não for um inteiro entre 1 e 65535.
    pub fn from_env() -> Result<Self, ConfigError>;
}
```

Atende aos Requirements 1.4–1.6 e 11.6: a falha de leitura interrompe `main` antes de `axum::serve`, com `std::process::exit(1)` e mensagem no stderr identificando a variável.

### Modelos (`models.rs`)

```rust
pub enum TipoAtivo { Acao, Fii, RendaFixa, Cripto, Etf, Outro }

pub struct Ativo {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nome: String,
    pub tipo: TipoAtivo,
    pub quantidade: Decimal,       // até 8 casas decimais
    pub preco_medio: Decimal,      // até 2 casas decimais
    pub valor_atual: Option<Decimal>, // None = valor indisponível (Requirement 7.3, 8.8)
    pub data_aquisicao: NaiveDate,
    pub criado_em: DateTime<Utc>,
    pub atualizado_em: DateTime<Utc>,
}

pub struct NovoAtivo { /* campos de entrada do formulário, antes da validação */ }
```

`valor_atual` é modelado como `Option<Decimal>` para representar diretamente "valor indisponível" sem sentinela mágico, o que simplifica tanto o cálculo financeiro quanto a renderização do indicador de indisponibilidade.

### Validador (`validation/mod.rs`)

```rust
pub struct ErrosValidacao(pub Vec<ErroCampo>); // um AppError especializado

pub struct ErroCampo { pub campo: &'static str, pub mensagem: String }

pub fn validar_cadastro_usuario(input: &NovoUsuarioInput) -> Result<(), ErrosValidacao>;
pub fn validar_login(input: &LoginInput) -> Result<(), ErrosValidacao>;
pub fn validar_ativo(
    input: &AtivoFormInput,
    ativos_existentes: &[NomeAtivoExistente], // para checagem de duplicidade
) -> Result<AtivoValidado, ErrosValidacao>;
```

`validar_ativo` executa **todas** as regras (nome, tipo, quantidade, preço médio, valor atual, data, duplicidade de nome) e acumula todos os `ErroCampo` encontrados antes de retornar, atendendo ao Requirement 5.9 (todas as mensagens em um único reenvio). A duplicidade de nome usa chave normalizada (trim + minúsculas) — Requirement 4.7/5.8.

### Parser e Formatador Monetário (`validation/money.rs`)

```rust
/// Usado nos campos de formulário: aceita "1,5" ou "1.5" como único separador decimal,
/// sem separador de milhar, sem prefixo "R$". Rejeita múltiplos separadores,
/// mais de 2 casas decimais (ou 8 para quantidade), negativos e valores fora da faixa.
pub fn parse_campo_formulario(texto: &str, max_casas: u32) -> Result<Decimal, ErroParse>;

/// Formata um Decimal em [0, 999_999_999.99] como "R$ 1.234,56"
/// (ponto de milhar, vírgula decimal, 2 casas, arredondamento meio-para-cima).
pub fn formatar_monetario(valor: Decimal) -> String;

/// Interpreta texto no formato produzido por `formatar_monetario`
/// (com prefixo "R$" e separador de milhar). Distinta de `parse_campo_formulario`.
pub fn parse_formatado(texto: &str) -> Result<Decimal, ErroParse>;
```

Duas funções de interpretação distintas (Requirement 13.1 vs. 13.4) evitam ambiguidade: o parser de formulário nunca espera "R$" ou separador de milhar; o parser de texto formatado sempre espera ambos.

### Cálculo da Carteira (`finance/mod.rs`)

```rust
pub struct ResumoCarteira {
    pub valor_total_investido: Decimal,
    pub valor_total_atual: Decimal,
    pub resultado_absoluto: Decimal,
    pub resultado_percentual: Option<Decimal>, // None quando investido == 0
    pub totais_por_tipo: BTreeMap<TipoAtivo, Decimal>,
    pub ativos_sem_valor_atual: Vec<Uuid>,
}

/// Pura, não depende de I/O nem de ordem dos ativos.
pub fn calcular_resumo(ativos: &[Ativo]) -> ResumoCarteira;

pub enum CriterioOrdenacao { Nome, ValorAtual, ResultadoPercentual }
pub fn ordenar_ativos(ativos: Vec<AtivoComResultado>, criterio: CriterioOrdenacao) -> Vec<AtivoComResultado>;
pub fn filtrar_por_tipo(ativos: Vec<Ativo>, tipo: Option<TipoAtivo>) -> Vec<Ativo>;
```

`calcular_resumo` é a função central para os Requirements 8 e 9: soma sem arredondamento intermediário (usa `Decimal` em toda a cadeia, arredondando somente na formatação de apresentação), exclui do atual os ativos sem `valor_atual`, mantém-nos no investido, e calcula totais por tipo sobre o conjunto de ativos com valor atual disponível.

### Repositório (`repository/mod.rs`)

```rust
#[async_trait]
pub trait Repositorio: Send + Sync {
    async fn criar_usuario(&self, novo: NovoUsuario) -> Result<Usuario, RepoError>;
    async fn buscar_usuario_por_nome(&self, nome: &str) -> Result<Option<Usuario>, RepoError>;

    async fn criar_ativo(&self, ativo: NovoAtivo) -> Result<Ativo, RepoError>;
    async fn listar_ativos_do_usuario(&self, user_id: Uuid) -> Result<Vec<Ativo>, RepoError>;
    async fn buscar_ativo(&self, id: Uuid, user_id: Uuid) -> Result<Option<Ativo>, RepoError>;
    async fn atualizar_ativo(&self, id: Uuid, user_id: Uuid, dados: AtivoValidado) -> Result<Ativo, RepoError>;
    async fn excluir_ativo(&self, id: Uuid, user_id: Uuid) -> Result<bool, RepoError>;
    async fn nomes_ativos_do_usuario(&self, user_id: Uuid) -> Result<Vec<String>, RepoError>;
}
```

Toda consulta que lê ou altera um `Ativo` recebe `user_id` como parâmetro de filtro (`WHERE id = $1 AND user_id = $2`), implementando o isolamento de carteira do Requirement 11.3/11.4 na camada de dados, não apenas na de rotas. Todas as queries usam bind parameters do SQLx (Requirement 11.2).

### Autenticação (`auth/mod.rs`)

```rust
pub fn hash_senha(senha: &str) -> String;          // password-auth, salt aleatório por senha
pub fn verificar_senha(senha: &str, hash: &str) -> bool;

pub struct Claims { pub sub: Uuid, pub exp: u64 /* ... */ }
pub fn emitir_jwt(user_id: Uuid, segredo: &str) -> Result<String, AuthError>; // exp = iat + 86400
pub fn verificar_jwt(token: &str, segredo: &str) -> Result<Claims, AuthError>;
```

O middleware de sessão (`auth/middleware.rs`) é um extractor Axum que lê o cookie assinado (`axum-extra` `cookie-signed`), chama `verificar_jwt` e injeta `Usuario` autenticado no contexto da requisição, ou segue como `Visitante` quando o token está ausente, expirado, malformado ou com assinatura inválida (Requirement 3.7) — sem diferenciar esses casos na resposta.

### Rotas (`routes/*.rs`)

Handlers finos: extraem o usuário da sessão (ou redirecionam para login), chamam validação, chamam repositório/finance, e renderizam o template Askama correspondente ou redirecionam. Erros de validação e erros internos fluem por `AppError` (`error.rs`), que mapeia para status HTTP e mensagem em português sem detalhes técnicos (Requirement 10.5), registrando o detalhe via `tracing::error!`.

## Data Models

### Tabela `usuarios`

| Coluna | Tipo | Observações |
|---|---|---|
| id | UUID PK | |
| nome_usuario | TEXT UNIQUE | comparação case-insensitive via índice `LOWER(nome_usuario)` |
| senha_hash | TEXT | nunca texto puro |
| criado_em | TIMESTAMPTZ | |

### Tabela `ativos`

| Coluna | Tipo | Observações |
|---|---|---|
| id | UUID PK | |
| user_id | UUID FK → usuarios.id | todas as queries filtram por esta coluna |
| nome | TEXT | único por `(user_id, LOWER(TRIM(nome)))` |
| tipo | TEXT (enum em app) | `Acao, FII, RendaFixa, Cripto, ETF, Outro` |
| quantidade | NUMERIC(20,8) | sem binário de ponto flutuante |
| preco_medio | NUMERIC(14,2) | |
| valor_atual | NUMERIC(14,2) NULL | `NULL` = indisponível |
| data_aquisicao | DATE | |
| criado_em | TIMESTAMPTZ | |
| atualizado_em | TIMESTAMPTZ | |

Restrição de unicidade: `UNIQUE (user_id, nome_normalizado)` onde `nome_normalizado` é uma coluna gerada (`LOWER(TRIM(nome))`) — garante a nível de banco o Requirement 4.7/4.8 além da checagem na camada de validação (defesa em profundidade).

### Migração de evolução (`<timestamp>_add_investment_fields.sql`)

Adiciona `tipo`, `quantidade`, `preco_medio`, `data_aquisicao` à tabela `ativos` existente (que hoje só tem nome e valor unitário), dentro de uma transação, com defaults por linha: `tipo = 'Outro'`, `quantidade = 1`, `preco_medio = valor_atual`, `data_aquisicao = CURRENT_DATE` (Requirement 4.3). Falha em qualquer linha provoca `ROLLBACK` da migração inteira (Requirement 4.4), relatando erro ao executor via código de saída do `sqlx migrate run`.

## Correctness Properties

*A property é uma característica ou comportamento que deve se manter verdadeiro em todas as execuções válidas de um sistema — essencialmente, uma afirmação formal sobre o que o sistema deve fazer. Propriedades funcionam como ponte entre especificações legíveis por humanos e garantias de correção verificáveis por máquina.*

As propriedades abaixo cobrem exclusivamente a lógica pura dos módulos `finance` e `validation::money`, que não dependem de banco de dados nem de I/O e por isso são adequados a testes baseados em propriedades. Regras de rota, autenticação e persistência (Requirements 1–3, 6, 7, 11, exceto as citadas) são verificadas por testes de integração e unitários de exemplo, descritos na Testing Strategy.

### Property 1: Valor_Total_Investido é a soma exata de quantidade × preço médio

Para toda lista de Ativos, `calcular_resumo(ativos).valor_total_investido` é igual à soma, calculada em `Decimal` sem arredondamento intermediário, de `quantidade * preco_medio` de cada Ativo da lista, incluindo os ativos sem `valor_atual` disponível.

**Validates: Requirements 8.1**

### Property 2: Valor_Total_Atual soma apenas ativos com valor atual disponível

Para toda lista de Ativos, `calcular_resumo(ativos).valor_total_atual` é igual à soma, em `Decimal` sem arredondamento intermediário, de `quantidade * valor_atual` apenas dos Ativos cujo `valor_atual` não é `None`; os Ativos com `valor_atual = None` não contribuem para esse total.

**Validates: Requirements 8.2, 8.8**

### Property 3: Resultado absoluto é a diferença entre os totais

Para toda lista de Ativos, `calcular_resumo(ativos).resultado_absoluto` é igual a `valor_total_atual - valor_total_investido`, podendo ser negativo, e para a carteira vazia esse valor é zero.

**Validates: Requirements 8.3, 8.5**

### Property 4: Resultado percentual é definido apenas quando o investido é positivo

Para toda lista de Ativos, se `valor_total_investido > 0`, então `resultado_percentual` é igual a `(resultado_absoluto / valor_total_investido) * 100`; se `valor_total_investido == 0` (incluindo a carteira vazia), `resultado_percentual` representa zero e nenhuma divisão por zero ocorre.

**Validates: Requirements 8.4, 8.5**

### Property 5: Totais por tipo refletem apenas ativos com valor atual disponível

Para toda lista de Ativos, para todo Tipo_de_Ativo presente, o total desse tipo em `totais_por_tipo` é igual à soma de `quantidade * valor_atual` dos Ativos desse tipo cujo `valor_atual` está disponível; se `valor_total_atual == 0`, o percentual de participação de cada tipo é zero.

**Validates: Requirements 8.6, 8.9**

### Property 6: Invariante — soma dos totais por tipo é igual ao Valor_Total_Atual

Para toda lista de Ativos, a soma de todos os valores em `totais_por_tipo` é igual a `valor_total_atual`, antes de qualquer arredondamento de apresentação.

**Validates: Requirements 8.10**

### Property 7: Confluência — ordem dos ativos não altera os totais calculados

Para toda lista de Ativos e toda permutação dessa lista, `calcular_resumo` aplicado à lista original e à lista permutada produz exatamente os mesmos `valor_total_investido`, `valor_total_atual`, `resultado_absoluto`, `resultado_percentual` e `totais_por_tipo`.

**Validates: Requirements 8.11**

### Property 8: Ordenação preserva o conjunto de ativos e respeita o critério

Para toda lista de Ativos e todo critério de ordenação válido (nome, valor atual da posição, resultado percentual), `ordenar_ativos` retorna uma lista com o mesmo multiconjunto de ativos da entrada, ordenada de forma crescente pelo critério informado (nome comparado sem diferenciar maiúsculas/minúsculas; demais critérios comparados numericamente).

**Validates: Requirements 9.7**

### Property 9: Filtro por tipo retorna somente ativos do tipo informado

Para toda lista de Ativos e todo Tipo_de_Ativo válido informado como filtro, todos os ativos retornados por `filtrar_por_tipo` pertencem a esse tipo, e nenhum ativo de outro tipo é incluído.

**Validates: Requirements 9.5**

### Property 10: Parser de campo de formulário aceita vírgula e ponto como equivalentes

Para todo número decimal `v` em `[0, 999_999_999.99]` com até 2 casas decimais, `parse_campo_formulario` aplicado ao texto de `v` com vírgula como separador decimal produz o mesmo `Decimal` que aplicado ao texto de `v` com ponto como separador decimal.

**Validates: Requirements 10.3**

### Property 11: Parser de campo de formulário rejeita formatos inválidos

Para todo texto contendo mais de um separador (de milhar ou decimal), mais de 2 casas decimais (ou mais de 8 para quantidade), valor negativo, valor acima do limite máximo, ou caracteres não numéricos além de ponto, vírgula e espaços nas extremidades, `parse_campo_formulario` retorna erro, e esse erro nunca ocorre para um texto que representa um valor numérico válido dentro da faixa permitida.

**Validates: Requirements 10.2, 10.4, 10.8, 13.1, 13.2**

### Property 12: Formatação monetária produz o padrão brasileiro

Para todo `Decimal` em `[0, 999_999_999.99]`, `formatar_monetario` produz um texto que começa com `"R$ "`, usa ponto como separador de milhar, vírgula como separador decimal, e termina com exatamente 2 casas decimais, com arredondamento meio-para-cima quando necessário.

**Validates: Requirements 8.7, 13.3, 9.9**

### Property 13: Round-trip de formatação e interpretação monetária

Para todo `Decimal` em `[0, 999_999_999.99]` com até 2 casas decimais, interpretar com `parse_formatado` o texto produzido por `formatar_monetario` reproduz o valor original, e formatar novamente esse valor reproduz exatamente o mesmo texto.

**Validates: Requirements 12.6, 13.4, 13.5**

### Property 14: Normalização de nome de ativo é consistente para checagem de duplicidade

Para todo par de textos que diferem apenas por maiúsculas/minúsculas ou por espaços nas extremidades, a chave normalizada usada para checagem de duplicidade de nome de Ativo é idêntica para ambos.

**Validates: Requirements 4.7, 5.8**

#### Reflexão sobre redundância

As propriedades 1–7 cobrem, sem sobreposição, cada fórmula do Requirement 8 e as duas propriedades explicitamente citadas no requisito (invariante e confluência); não foram combinadas porque cada uma varia uma fórmula ou conjunto de entradas diferente (ex.: Property 2 isola o tratamento de `valor_atual` ausente, que Property 1 não testa). As propriedades 10 e 11 tratam, respectivamente, o caso de aceitação e o de rejeição do parser de formulário e não são fundidas porque usam estratégias de geração opostas (valores válidos vs. textos malformados). A Property 13 já é o round-trip que subsome qualquer propriedade isolada de "parse preserva formatação"; nenhuma propriedade adicional de round-trip parcial foi incluída.

## Error Handling

- **`AppError`** (`error.rs`, via `thiserror`) centraliza a conversão de erros internos em respostas HTTP:
  - `AppError::Validacao(ErrosValidacao)` → reexibe o formulário (200) com os erros por campo.
  - `AppError::NaoEncontrado` → 404 com página de erro padronizada ("Ativo não encontrado" / "Página não encontrada").
  - `AppError::NaoAutorizado` → usado para CSRF ausente/inválido e para acesso a recurso de outro usuário; sempre com a mesma resposta de "não encontrado" quando a causa for ativo de outro usuário, para não revelar existência (Requirement 11.4).
  - `AppError::Interno(_)` (erros de banco, I/O) → 500, mensagem genérica em português ao usuário, detalhe técnico registrado via `tracing::error!` e nunca exposto na resposta (Requirement 10.5).
- Erros de validação sempre se acumulam em `ErrosValidacao` (um `Vec<ErroCampo>`) antes de retornar ao handler, nunca interrompendo na primeira falha, para permitir a exibição simultânea exigida pelo Requirement 5.9.
- Falhas de persistência (criação, edição, exclusão) nunca deixam estado parcial: cada operação de escrita é uma única instrução SQL (ou transação) por ativo; em caso de erro, o handler reexibe o formulário com os dados informados e mensagem de erro geral, sem alterar o Ativo armazenado (Requirements 5.10, 6.7, 7.6).
- Erros de configuração ausente/invalida (Requirements 1.5, 1.6, 11.6) interrompem a inicialização do processo antes de abrir a porta HTTP, com saída não-zero e mensagem no stderr identificando a variável — tratados em `main.rs`, não como `AppError` HTTP.
- O middleware de CSRF rejeita requisições de alteração sem token válido com `AppError::NaoAutorizado`, registrando o evento via `tracing::warn!` (Requirement 11.7).

## Testing Strategy

**Abordagem dual**: testes de propriedade cobrem a lógica pura e de alto volume de entradas (`finance`, `validation::money`, normalização de nomes, ordenação/filtro); testes unitários de exemplo cobrem casos específicos de validação e fórmulas (um caso por regra, conforme Requirement 12.2); testes de integração cobrem rotas HTTP completas contra um PostgreSQL de teste.

### Testes de propriedade

- Biblioteca: `proptest` (crate madura para Rust, integra bem com `cargo test` padrão, sem necessidade de framework externo).
- Cada property do design é implementada como um único teste `proptest!` configurado para no mínimo 100 casos (`ProptestConfig { cases: 100, .. }`).
- Cada teste é marcado com um comentário no formato:
  `// Feature: rust-investment-portfolio, Property N: <enunciado resumido>`
- Geradores (`proptest::strategy`) produzem: `Decimal` dentro das faixas de negócio (0 a 999.999.999,99 para valores monetários, 0 a 999.999.999,99999999 para quantidade), listas de `Ativo` com tipos variados e `valor_atual` opcional, permutações de listas (via `proptest::sample` ou embaralhamento manual com seed controlada) e textos malformados para o parser (múltiplos separadores, caracteres inválidos, negativos).
- As Properties 6 e 7 (Requirement 12.5) e a Property 13 (Requirement 12.6) usam explicitamente ao menos 100 casos gerados aleatoriamente, conforme exigido.

### Testes unitários de exemplo

- Um teste com entrada válida e um com entrada inválida para cada regra de validação dos Requirements 2 e 5 (nome de usuário, senha, nome de ativo, tipo, quantidade, preço médio, valor atual, data de aquisição, duplicidade), cada teste de entrada inválida verificando o campo identificado no erro (Requirement 12.2).
- Um teste por fórmula do Requirement 8 cobrindo: carteira vazia, um ativo, vários ativos de tipos diferentes, resultado negativo (Requirement 12.1) — complementares às properties, fixando casos de regressão legíveis.
- Testes de hash de senha: duas chamadas de hash para a mesma senha produzem valores diferentes (salt aleatório); `verificar_senha` aceita a senha correta e rejeita a incorreta.
- Testes de JWT: token recém-emitido é válido; token com assinatura adulterada, expirado (tempo simulado) ou malformado é rejeitado; expiração é exatamente 86.400 segundos após emissão.

### Testes de integração

- Executados contra um PostgreSQL de teste (schema preparado via `sqlx migrate run` antes da suíte, conforme Requirement 12.7), cobrindo rotas de cadastro, login, logout, criação, listagem, edição e exclusão de ativos, com ao menos um caso de sucesso e um de falha por rota (Requirement 12.3).
- Teste dedicado de isolamento entre usuários: Usuário A autenticado não consegue listar, editar ou excluir Ativos de Usuário B; cada tentativa é verificada por não alterar os dados de B (Requirement 12.4).
- Se o PostgreSQL de teste estiver indisponível, a suíde falha com código de saída diferente de zero e mensagem de erro de conexão, sem reportar sucesso (Requirement 12.8) — comportamento padrão do driver SQLx ao falhar a conexão, verificado explicitamente em um teste que assume banco ausente (ambiente de CI dedicado) ou documentado no README quando não houver ambiente de verificação automatizado para esse caso.

### Cobertura por camada

| Camada | Tipo de teste | Exemplos |
|---|---|---|
| `finance` | Propriedade | Properties 1–9 |
| `validation::money` | Propriedade | Properties 10–13 |
| `validation` (regras de negócio) | Unitário + Propriedade | normalização de nome (Property 14), regras de campo (exemplo válido/inválido) |
| `auth` | Unitário | hash, JWT válido/inválido/expirado |
| `repository` + `routes` | Integração | CRUD de ativos, auth, isolamento entre usuários |
