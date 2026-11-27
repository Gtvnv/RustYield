# Implementation Plan: RustYield - Carteira de Investimentos

## Overview

Plano incremental em Rust (Axum, Askama, SQLx/PostgreSQL, rust_decimal, proptest). A ordem é: base do projeto Cargo, migrações e modelos, módulos puros (`validation::money`, `finance`, `validation`), repositório, autenticação/sessão/CSRF, rotas e templates, testes de integração e README. Cada etapa termina integrada à anterior, sem código órfão.

Decisão sobre CSRF (o design deixava em aberto): o token anti-CSRF é derivado do JWT da sessão, calculado como HMAC-SHA256 (chave = segredo do JWT) sobre o `sub` e o `iat` do JWT, em hexadecimal. Nada é armazenado no servidor. O token é renderizado em um campo oculto `csrf_token` nos formulários de criação, edição e exclusão de ativo, e comparado em tempo constante no servidor. Requisições de alteração sem token ou com token divergente retornam 403 e registram `tracing::warn!`.

Decisão sobre o teste com banco indisponível (Requirement 12.8): não haverá teste automatizado dedicado. O comportamento (falha de conexão do SQLx com código de saída diferente de zero) será documentado como nota no README.

## Tasks

- [ ] 1. Recriar a base do projeto Cargo
  - [ ] 1.1 Criar o projeto Cargo, dependências e arquivos de apoio
    - Criar `Cargo.toml` com axum 0.8, axum-extra 0.12 (`cookie-signed`), askama 0.15 (`derive`), sqlx 0.8 (`macros`, `postgres`, `runtime-tokio`, `uuid`, `chrono`, `rust_decimal`, `migrate`), jwt-simple 0.12, password-auth 1.0, thiserror 2.0, tracing, tracing-subscriber, tokio, rust_decimal, uuid, chrono, async-trait, hmac, sha2 e serde; `proptest` e `tower` (para `oneshot`) em `dev-dependencies`
    - Criar a árvore de módulos do design com arquivos mínimos que compilam: `config`, `app`, `error`, `models`, `auth/{mod,middleware}`, `validation/{mod,money,usuario,ativo}`, `finance`, `repository`, `routes/{mod,auth,ativos,dashboard}`, e o diretório `templates/`
    - Expor um `lib.rs` com os módulos, para que `tests/` os importe, e manter `main.rs` fino
    - Criar `docker-compose.yml` com um serviço PostgreSQL de desenvolvimento
    - Criar `.gitignore` listando `target/` e `.env`
    - Criar `.env.example` com `DATABASE_URL`, `JWT_SECRET` e `PORT`, só com valores fictícios
    - Confirmar que `cargo build` compila sem erros
    - _Requirements: 1.1, 1.2, 1.7, 1.8, 14.8_

  - [ ] 1.2 Implementar configuração e tipos de erro da aplicação
    - Em `config.rs`, implementar `Config::from_env()` lendo `DATABASE_URL`, `JWT_SECRET` e `PORT`. Retornar `ConfigError` que identifica a variável ausente ou vazia, e erro de porta inválida quando não for inteiro entre 1 e 65535
    - Em `main.rs`, ao falhar a leitura, escrever a mensagem no stderr e chamar `std::process::exit(1)` antes de abrir a porta
    - Em `error.rs`, implementar `AppError` com `thiserror` (`Validacao`, `NaoEncontrado`, `NaoAutorizado`, `Interno`), `ErroCampo` e `ErrosValidacao`, e a conversão para resposta HTTP em português. Erros internos registram o detalhe com `tracing::error!` e retornam mensagem genérica com status 500
    - _Requirements: 1.4, 1.5, 1.6, 10.5, 10.7, 11.6_

  - [ ]* 1.3 Escrever testes unitários de `Config::from_env`
    - Cobrir variáveis válidas, cada variável ausente ou vazia (a mensagem cita o nome) e porta inválida (`0`, `70000`, `abc`)
    - Serializar o acesso às variáveis de ambiente nos testes (por exemplo com um `Mutex` estático)
    - _Requirements: 1.4, 1.5, 1.6_

- [ ] 2. Migrações e modelos de domínio
  - [ ] 2.1 Criar as migrações SQL
    - Criar `migrations/<timestamp>_init.sql` com `usuarios` (índice único em `LOWER(nome_usuario)`) e a versão inicial de `ativos` (nome e valor unitário)
    - Criar `migrations/<timestamp>_add_investment_fields.sql` com `tipo`, `quantidade NUMERIC(20,8)`, `preco_medio NUMERIC(14,2)`, `data_aquisicao DATE`, `valor_atual NUMERIC(14,2) NULL`, `criado_em` e `atualizado_em`. Os padrões por linha são `tipo='Outro'`, `quantidade=1`, `preco_medio=valor_atual` e `data_aquisicao=CURRENT_DATE`. A migração roda dentro de uma transação
    - Adicionar a coluna gerada `nome_normalizado` (`LOWER(TRIM(nome))`) e `UNIQUE (user_id, nome_normalizado)`
    - Usar prefixos de data e hora em ordem cronológica crescente
    - _Requirements: 1.3, 4.2, 4.3, 4.4, 4.7, 4.8_

  - [ ] 2.2 Implementar os modelos de domínio
    - Em `models.rs`, implementar `TipoAtivo` (Acao, Fii, RendaFixa, Cripto, Etf, Outro) com conversão de e para texto (`Acao`, `FII`, `RendaFixa`, `Cripto`, `ETF`, `Outro`), `Ord` (para uso como chave de `BTreeMap`) e lista de todos os valores
    - Implementar `Usuario`, `NovoUsuario`, `Ativo` (com `valor_atual: Option<Decimal>`), `NovoAtivo`, `AtivoValidado`, `AtivoComResultado` e as entradas de formulário `AtivoFormInput`, `NovoUsuarioInput` e `LoginInput`
    - _Requirements: 4.1, 4.2, 5.1_

  - [ ]* 2.3 Criar os geradores `proptest` compartilhados
    - Criar `tests/common/mod.rs` com estratégias para: `Decimal` monetário em [0, 999.999.999,99] com 2 casas, quantidade com até 8 casas, `TipoAtivo`, `Ativo` com `valor_atual` opcional, listas de `Ativo`, permutações de uma lista (embaralhamento com seed controlada) e textos numéricos malformados (múltiplos separadores, caracteres inválidos, negativos, casas excedentes, acima do limite)
    - _Requirements: 12.5, 12.6_

- [ ] 3. Parser e formatador monetário
  - [ ] 3.1 Implementar `validation/money.rs`
    - Implementar `parse_campo_formulario(texto, max_casas)`: aceita vírgula ou ponto como único separador decimal, ignora espaços nas extremidades, rejeita vazio, caracteres não numéricos, mais de um separador, casas acima de `max_casas`, negativos e valores fora da faixa. Retorna `ErroParse` com o motivo
    - Implementar `formatar_monetario(Decimal)` no formato `R$ 1.234,56` com arredondamento meio-para-cima, usando `RoundingStrategy::MidpointAwayFromZero`
    - Implementar `parse_formatado(texto)` para o prefixo `R$ `, ponto de milhar e vírgula decimal, como função distinta da de formulário
    - Tratar a quantidade (até 8 casas, no máximo 12 dígitos inteiros) com limites próprios que geram a mensagem de 12 dígitos inteiros e 8 casas decimais
    - _Requirements: 8.7, 9.9, 10.2, 10.3, 10.4, 10.8, 13.1, 13.2, 13.3, 13.4_

  - [ ]* 3.2 Escrever teste de propriedade para equivalência de vírgula e ponto
    - **Property 10: Parser de campo de formulário aceita vírgula e ponto como equivalentes**
    - **Validates: Requirements 10.3**
    - Arquivo `tests/prop_money_p10.rs`, com no mínimo 100 casos

  - [ ]* 3.3 Escrever teste de propriedade para rejeição de formatos inválidos
    - **Property 11: Parser de campo de formulário rejeita formatos inválidos**
    - **Validates: Requirements 10.2, 10.4, 10.8, 13.1, 13.2**
    - Arquivo `tests/prop_money_p11.rs`, com no mínimo 100 casos. Também verificar que valores válidos nunca são rejeitados

  - [ ]* 3.4 Escrever teste de propriedade para o padrão monetário brasileiro
    - **Property 12: Formatação monetária produz o padrão brasileiro**
    - **Validates: Requirements 8.7, 13.3, 9.9**
    - Arquivo `tests/prop_money_p12.rs`, com no mínimo 100 casos

  - [ ]* 3.5 Escrever teste de propriedade de round-trip monetário
    - **Property 13: Round-trip de formatação e interpretação monetária**
    - **Validates: Requirements 12.6, 13.4, 13.5**
    - Arquivo `tests/prop_money_p13.rs`, com no mínimo 100 casos

  - [ ]* 3.6 Escrever testes unitários de exemplo para o módulo monetário
    - Casos: `1234.5` vira `R$ 1.234,50`, `0` vira `R$ 0,00`, `"1,5"` e `"1.5"` dão 1,5, `"1.234,56"` e `"1,2,3"` são rejeitados, `"-1"`, `""` e `"abc"` são rejeitados, e o limite máximo
    - _Requirements: 10.3, 10.4, 13.1, 13.2, 13.3_

- [ ] 4. Cálculo da carteira
  - [ ] 4.1 Implementar `calcular_resumo` em `finance/mod.rs`
    - Implementar `ResumoCarteira` e `calcular_resumo(&[Ativo])` como função pura em `Decimal`, sem arredondamento intermediário. O investido inclui todos os ativos. O atual e os totais por tipo só somam ativos com `valor_atual` disponível. Preencher `ativos_sem_valor_atual`
    - O resultado absoluto é atual menos investido. O percentual é `None` quando o investido é zero, e a apresentação mostra 0,00%. O percentual de participação por tipo é zero quando o atual é zero
    - Carteira vazia retorna tudo zero
    - _Requirements: 8.1, 8.2, 8.3, 8.4, 8.5, 8.6, 8.8, 8.9_

  - [ ] 4.2 Implementar ordenação e filtro
    - Implementar `ordenar_ativos` por nome (sem diferenciar maiúsculas e minúsculas), valor atual da posição ou resultado percentual (ordem numérica crescente, com valores indisponíveis ao final), e `filtrar_por_tipo`
    - Implementar o parsing do parâmetro de ordenação e de tipo, que retorna aviso quando o valor é inválido (o filtro é ignorado ou usa a ordenação padrão por nome)
    - Implementar o cálculo do valor da posição e do resultado percentual por ativo (`AtivoComResultado`)
    - _Requirements: 7.1, 7.2, 7.3, 9.5, 9.6, 9.7, 9.8_

  - [ ]* 4.3 Escrever teste de propriedade para o valor total investido
    - **Property 1: Valor_Total_Investido é a soma exata de quantidade × preço médio**
    - **Validates: Requirements 8.1**
    - Arquivo `tests/prop_finance_p1.rs`

  - [ ]* 4.4 Escrever teste de propriedade para o valor total atual
    - **Property 2: Valor_Total_Atual soma apenas ativos com valor atual disponível**
    - **Validates: Requirements 8.2, 8.8**
    - Arquivo `tests/prop_finance_p2.rs`

  - [ ]* 4.5 Escrever teste de propriedade para o resultado absoluto
    - **Property 3: Resultado absoluto é a diferença entre os totais**
    - **Validates: Requirements 8.3, 8.5**
    - Arquivo `tests/prop_finance_p3.rs`

  - [ ]* 4.6 Escrever teste de propriedade para o resultado percentual
    - **Property 4: Resultado percentual é definido apenas quando o investido é positivo**
    - **Validates: Requirements 8.4, 8.5**
    - Arquivo `tests/prop_finance_p4.rs`

  - [ ]* 4.7 Escrever teste de propriedade para os totais por tipo
    - **Property 5: Totais por tipo refletem apenas ativos com valor atual disponível**
    - **Validates: Requirements 8.6, 8.9**
    - Arquivo `tests/prop_finance_p5.rs`

  - [ ]* 4.8 Escrever teste de propriedade para o invariante dos totais por tipo
    - **Property 6: Invariante, soma dos totais por tipo é igual ao Valor_Total_Atual**
    - **Validates: Requirements 8.10, 12.5**
    - Arquivo `tests/prop_finance_p6.rs`, com no mínimo 100 casos

  - [ ]* 4.9 Escrever teste de propriedade de confluência
    - **Property 7: Confluência, a ordem dos ativos não altera os totais calculados**
    - **Validates: Requirements 8.11, 12.5**
    - Arquivo `tests/prop_finance_p7.rs`, com no mínimo 100 casos

  - [ ]* 4.10 Escrever teste de propriedade para a ordenação
    - **Property 8: Ordenação preserva o conjunto de ativos e respeita o critério**
    - **Validates: Requirements 9.7**
    - Arquivo `tests/prop_finance_p8.rs`

  - [ ]* 4.11 Escrever teste de propriedade para o filtro por tipo
    - **Property 9: Filtro por tipo retorna somente ativos do tipo informado**
    - **Validates: Requirements 9.5**
    - Arquivo `tests/prop_finance_p9.rs`

  - [ ]* 4.12 Escrever testes unitários das fórmulas da carteira
    - Arquivo `tests/finance_unit.rs`, com um teste por fórmula (investido, atual, resultado e total por tipo). Cobrir carteira vazia, um ativo, vários ativos de tipos diferentes, resultado negativo e ativo sem valor atual
    - _Requirements: 12.1, 8.1, 8.2, 8.3, 8.6, 8.8_

- [ ] 5. Checkpoint - Módulos puros
  - Ensure all tests pass, ask the user if questions arise.

- [ ] 6. Validação de formulários
  - [ ] 6.1 Implementar validação de usuário e login em `validation/usuario.rs`
    - `validar_cadastro_usuario`: nome de 3 a 32 caracteres e senha de 8 a 128, com mensagens que informam o intervalo
    - `validar_login`: usuário e senha não vazios e com no máximo 256 caracteres. Qualquer falha usa a mensagem única "Usuário ou senha inválidos"
    - Acumular todos os `ErroCampo`
    - _Requirements: 2.1, 2.3, 2.4, 3.2, 3.3, 10.1, 10.7_

  - [ ] 6.2 Implementar validação de ativo em `validation/ativo.rs`
    - Implementar `normalizar_nome` (trim e minúsculas) e `validar_ativo(input, ativos_existentes)`. Validar nome (obrigatório, no máximo 100 caracteres após trim), tipo (um dos valores aceitos), quantidade (> 0, até 999.999.999,99999999, 8 casas), preço médio e valor atual (0,01 a 999.999.999,99), data (válida e não posterior à data atual) e duplicidade de nome ("Já existe um ativo com este nome na sua carteira")
    - Receber o `id` do ativo editado para que a duplicidade na edição ignore o próprio registro
    - Acumular todos os erros e retornar `AtivoValidado` apenas quando não houver nenhum
    - Usar `parse_campo_formulario` e mapear `ErroParse` para mensagens por campo
    - _Requirements: 4.6, 4.7, 4.8, 5.3, 5.4, 5.5, 5.6, 5.7, 5.8, 5.9, 6.3, 10.2, 10.4, 10.8_

  - [ ]* 6.3 Escrever teste de propriedade para a normalização de nome
    - **Property 14: Normalização de nome de ativo é consistente para checagem de duplicidade**
    - **Validates: Requirements 4.7, 5.8**
    - Arquivo `tests/prop_validation_p14.rs`

  - [ ]* 6.4 Escrever testes unitários das regras de validação
    - Arquivo `tests/validation_unit.rs`: para cada regra dos Requirements 2 e 5, um teste com entrada válida e um com entrada inválida. Cada teste inválido verifica o campo identificado no erro. Incluir um teste que acumula vários erros no mesmo envio
    - _Requirements: 12.2, 2.1, 2.3, 2.4, 5.3, 5.4, 5.5, 5.6, 5.7, 5.8, 5.9_

- [ ] 7. Repositório
  - [ ] 7.1 Implementar o trait `Repositorio` e a implementação SQLx
    - Implementar o trait com `criar_usuario`, `buscar_usuario_por_nome` (sem diferenciar maiúsculas de minúsculas), `criar_ativo`, `listar_ativos_do_usuario`, `buscar_ativo`, `atualizar_ativo`, `excluir_ativo` e `nomes_ativos_do_usuario`
    - Usar `PgPool`, consultas parametrizadas e filtro `user_id` em toda operação sobre ativo. `atualizar_ativo` atualiza `atualizado_em` e preserva `criado_em`. `excluir_ativo` retorna `false` quando nada foi afetado
    - Mapear violação de unicidade para um `RepoError` específico (nome de usuário ou de ativo duplicado), e os demais erros para `Interno`
    - Expor uma função que roda `sqlx::migrate!()` e um construtor de pool
    - _Requirements: 2.2, 2.6, 4.1, 4.5, 5.2, 5.10, 6.2, 6.7, 7.1, 7.4, 7.5, 7.6, 11.2, 11.3, 11.4_

- [ ] 8. Autenticação, sessão e CSRF
  - [ ] 8.1 Implementar hash de senha e JWT em `auth/mod.rs`
    - `hash_senha` e `verificar_senha` com `password-auth` (salt aleatório por senha)
    - `emitir_jwt` com expiração de exatamente 86.400 s após a emissão e `verificar_jwt` com `Claims { sub, exp, iat }`. Rejeitar assinatura inválida, token expirado e token malformado
    - _Requirements: 2.1, 3.1, 3.9, 11.5_

  - [ ] 8.2 Implementar o extractor de sessão e o token CSRF em `auth/middleware.rs`
    - Extractor que lê o cookie assinado (`axum-extra`, `cookie-signed`), chama `verificar_jwt` e produz `Usuario` autenticado ou `Visitante`, sem distinguir token ausente, expirado, malformado ou inválido
    - Funções de cookie: criar com `HttpOnly`, `SameSite=Lax` e expiração igual à do JWT, e remover
    - `gerar_token_csrf(jwt, segredo)`: HMAC-SHA256 sobre `sub` e `iat` do JWT, em hexadecimal. `validar_token_csrf` compara em tempo constante. Falha vira `AppError::NaoAutorizado` com `tracing::warn!`
    - Extractor `UsuarioAutenticado` que redireciona o Visitante para `/login`, sem revelar conteúdo protegido
    - _Requirements: 3.1, 3.4, 3.5, 3.6, 3.7, 3.8, 3.9, 11.7_

  - [ ]* 8.3 Escrever testes unitários de autenticação e CSRF
    - Hash: duas chamadas com a mesma senha geram valores diferentes. `verificar_senha` aceita a senha correta e rejeita a incorreta
    - JWT: token novo é válido, assinatura adulterada, expirado e malformado são rejeitados, e `exp - iat == 86400`
    - CSRF: o token é determinístico para o mesmo JWT, difere entre sessões e rejeita token vazio ou alterado
    - _Requirements: 3.7, 3.9, 11.5, 11.7_

- [ ] 9. Rotas e templates
  - [ ] 9.1 Montar o `AppState`, o roteador e a base visual
    - Em `app.rs`, definir `AppState` (repositório como `Arc<dyn Repositorio>`, `Config` e chave do cookie) e `criar_router(state)` com registro das rotas, `fallback` 404 e tratamento de erros
    - Criar o layout base Askama, a página de erro (404 com link para a página inicial, 403 e 500 genéricos) e o CSS responsivo para larguras de 360 a 1920 px, sem rolagem horizontal
    - Todas as mensagens em português; templates com escape automático do Askama ativo
    - _Requirements: 9.12, 10.5, 10.6, 10.7, 11.1_

  - [ ] 9.2 Implementar rotas de cadastro, login e logout
    - Rotas `GET/POST /cadastro`, `GET/POST /login` e `POST /logout`, com os templates `cadastro.html` e `login.html`
    - Cadastro: validar, rejeitar nome duplicado com "Nome de usuário já está em uso", manter o formulário preenchido sem a senha e redirecionar para `/login` em caso de sucesso. Falha interna mostra mensagem de falha temporária
    - Login: criar a sessão e redirecionar para o Dashboard. Credenciais incorretas, usuário inexistente e entradas inválidas mostram a mesma mensagem "Usuário ou senha inválidos" e não definem cookie
    - Logout: remover o cookie e redirecionar para `/login`
    - _Requirements: 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 3.1, 3.2, 3.3, 3.4, 3.5, 9.10, 9.11_

  - [ ] 9.3 Implementar as rotas de ativos e o formulário
    - Rotas `GET /ativos/novo`, `POST /ativos`, `GET /ativos/{id}/editar`, `POST /ativos/{id}` e `POST /ativos/{id}/excluir`, com `ativo_form.html` (select de tipo com todos os valores, campos obrigatórios, campo oculto `csrf_token`, erros junto a cada campo e valores preservados)
    - Validar o token CSRF antes de qualquer alteração. Em criação, associar o ativo ao usuário autenticado. Em edição e exclusão, ativo inexistente ou de outro usuário retorna o mesmo 404 "Ativo não encontrado"
    - Em erro de validação, reexibir o formulário com todos os erros ao mesmo tempo. Em falha de persistência, reexibir com mensagem geral sem alterar os dados armazenados
    - Mensagens de sucesso e erro após o redirecionamento por parâmetro de consulta ou cookie de flash
    - _Requirements: 4.5, 5.1, 5.2, 5.9, 5.10, 6.1, 6.2, 6.4, 6.5, 6.6, 6.7, 7.4, 7.5, 7.6, 11.3, 11.4, 11.7_

  - [ ] 9.4 Implementar o Dashboard
    - Rota `GET /` com `dashboard.html`: cartões de Valor_Total_Investido, Valor_Total_Atual e Resultado (valor e percentual com 2 casas), nome do usuário e botão de sair
    - Resultado negativo com sinal "−" e cor distintos. Aviso de valor atual incompleto identificando os ativos afetados. Indicador de valor indisponível por ativo
    - Distribuição por tipo (somente tipos presentes), tabela de ativos com todas as colunas de 7.2, filtro por `tipo` e ordenação por `ordem`, com aviso quando o parâmetro for inválido. Ordenação padrão por nome
    - Carteira vazia: R$ 0,00, 0,00%, mensagem com link para o formulário e sem lista
    - Botão de excluir com confirmação que cita o nome do ativo (`confirm()` no navegador, enviando o formulário POST com token CSRF só após confirmar)
    - Formatar valores com `formatar_monetario`
    - _Requirements: 7.1, 7.2, 7.3, 7.7, 7.8, 7.9, 8.5, 8.8, 9.1, 9.2, 9.3, 9.4, 9.5, 9.6, 9.7, 9.8, 9.9, 9.10, 9.11_

  - [ ] 9.5 Ligar tudo em `main.rs`
    - Inicializar `tracing-subscriber`, ler `Config`, criar o pool, executar as migrações, construir o `AppState` e o router, e chamar `axum::serve` na porta configurada
    - _Requirements: 1.4, 1.5, 1.6, 11.6_

- [ ] 10. Checkpoint - Aplicação completa
  - Ensure all tests pass, ask the user if questions arise.

- [ ] 11. Testes de integração
  - [ ] 11.1 Criar a infraestrutura de testes de integração
    - Criar `tests/common/db.rs` (e declará-lo em `tests/common/mod.rs`) que lê `DATABASE_URL` de teste, conecta ao PostgreSQL, executa `sqlx::migrate!()` antes dos testes, limpa as tabelas entre casos e monta o router com `tower::ServiceExt::oneshot`
    - Incluir ajudantes para cadastrar, fazer login e capturar o cookie de sessão e o token CSRF da página
    - Se a conexão falhar, o teste deve falhar com a mensagem do erro de conexão (sem `skip` silencioso)
    - Executar os testes de integração em série, ou com bancos isolados, para evitar interferência
    - _Requirements: 12.3, 12.7, 12.8_

  - [ ]* 11.2 Escrever testes de integração de cadastro, login e logout
    - Arquivo `tests/integration_auth.rs`: sucesso e falha de cada rota (cadastro válido, nome duplicado sem diferenciar caixa, senha curta, login correto, login incorreto com a mensagem única, logout removendo o cookie e acesso protegido sem sessão redirecionando para `/login`)
    - _Requirements: 12.3, 2.1, 2.2, 2.3, 2.4, 3.1, 3.2, 3.4, 3.5, 3.6_

  - [ ]* 11.3 Escrever testes de integração de criação, listagem, edição e exclusão de ativos
    - Arquivo `tests/integration_ativos.rs`: sucesso e falha de cada rota (ativo válido, inválido com vários erros ao mesmo tempo, nome duplicado, edição válida preservando `criado_em`, edição de ativo inexistente com 404, exclusão com sucesso, listagem ordenada, filtro e ordenação inválidos e Dashboard com carteira vazia)
    - Verificar o escape de HTML do nome do ativo (por exemplo `<script>`)
    - _Requirements: 12.3, 5.2, 5.8, 5.9, 6.2, 6.4, 6.5, 7.1, 7.4, 9.2, 9.6, 9.8, 11.1_

  - [ ]* 11.4 Escrever testes de isolamento entre usuários
    - Arquivo `tests/integration_isolamento.rs`: o Usuário A não lista, não edita e não exclui ativos do Usuário B. A resposta é idêntica à de ativo inexistente (404) e os dados de B permanecem inalterados. Dois usuários podem usar o mesmo nome de ativo
    - _Requirements: 12.4, 4.8, 6.6, 7.5, 11.3, 11.4_

  - [ ]* 11.5 Escrever testes de integração de CSRF
    - Arquivo `tests/integration_csrf.rs`: criação, edição e exclusão sem token ou com token alterado retornam 403 e não alteram dados. Com token válido a operação ocorre
    - _Requirements: 11.7_

- [ ] 12. Documentação
  - [ ] 12.1 Escrever o `README.md`
    - Visão geral (1 a 3 parágrafos), tecnologias com nome e versão, passos numerados de execução (pré-requisitos com versões mínimas, `cp .env.example .env`, `docker compose up -d`, `sqlx migrate run`, `cargo run` e o endereço e a porta), melhorias implementadas (um item por melhoria, até 2 frases), como executar os testes (comando exato `cargo test`, pré-requisito de banco de teste em execução e resultado esperado), aprendizados (no mínimo 3 itens) e solução de problemas (porta em uso, banco indisponível, migrações não aplicadas, variáveis ausentes)
    - Incluir a nota sobre o banco de teste indisponível: os testes de integração falham com código diferente de zero e mensagem de conexão, nunca como aprovados
    - Descrever o esquema de CSRF adotado, em uma seção curta de segurança
    - Tratar o projeto como autoral e não usar os termos "bootcamp", "desafio" nem nomes de instituições de ensino. Referenciar `.env.example` pelo nome
    - _Requirements: 14.1, 14.2, 14.3, 14.4, 14.5, 14.6, 14.7, 14.8, 14.9, 12.8_

- [ ] 13. Final checkpoint - Ensure all tests pass
  - Ensure all tests pass, ask the user if questions arise.

## Notes

- Tarefas marcadas com `*` são opcionais e podem ser puladas para um MVP mais rápido
- Cada tarefa referencia requisitos específicos para rastreabilidade
- Os checkpoints garantem validação incremental
- Testes de propriedade (proptest, mínimo de 100 casos) validam propriedades universais. Cada um usa o comentário `// Feature: rust-investment-portfolio, Property N: <enunciado>`
- Testes unitários validam exemplos e casos de borda. Testes de integração exigem PostgreSQL de teste em execução
- Fluxo de versionamento (Requirement 15): em `github.com/Gtvnv/*` novo, commits diretos na `main` são permitidos. Em outros remotos, usar branch de trabalho e Pull Request. Nunca commitar `.env`

## Task Dependency Graph

```json
{
  "waves": [
    { "id": 0, "tasks": ["1.1"] },
    { "id": 1, "tasks": ["1.2", "2.1", "2.2"] },
    { "id": 2, "tasks": ["1.3", "2.3", "3.1", "4.1", "6.1", "7.1", "8.1"] },
    { "id": 3, "tasks": ["3.2", "3.3", "3.4", "3.5", "3.6", "4.2", "6.2", "8.2"] },
    { "id": 4, "tasks": ["4.3", "4.4", "4.5", "4.6", "4.7", "4.8", "4.9", "4.10", "4.11", "4.12", "6.3", "6.4", "8.3", "9.1"] },
    { "id": 5, "tasks": ["9.2", "9.3", "9.4"] },
    { "id": 6, "tasks": ["9.5", "11.1"] },
    { "id": 7, "tasks": ["11.2", "11.3", "11.4", "11.5", "12.1"] }
  ]
}
```
