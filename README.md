# RustYield

## Visão geral

RustYield é uma aplicação web de carteira de investimentos escrita em Rust. Ela resolve o problema de acompanhar, em um só lugar, quanto foi investido, quanto a carteira vale hoje e qual é o resultado, sem planilhas.

Cada usuário se cadastra, entra com nome de usuário e senha e passa a ter uma carteira própria. Na carteira é possível cadastrar, editar, listar e excluir ativos (ações, FIIs, renda fixa, cripto, ETFs e outros), informando tipo, quantidade, preço médio, valor unitário atual e data de aquisição.

O dashboard mostra o valor total investido, o valor total atual, o resultado (em reais e em percentual) e a distribuição por tipo de ativo, com filtro por tipo e ordenação. Valores são exibidos no padrão brasileiro (`R$ 1.234,56`) e os campos numéricos aceitam vírgula ou ponto como separador decimal.

## Tecnologias

As versões abaixo são as faixas declaradas em `Cargo.toml`.

- Rust, edição 2021 (toolchain estável recente, veja os pré-requisitos)
- [Axum](https://crates.io/crates/axum) 0.8: servidor HTTP e rotas
- axum-extra 0.12 (recurso `cookie-signed`): cookies assinados
- [Askama](https://crates.io/crates/askama) 0.15: páginas HTML renderizadas no servidor (diretório `templates/`)
- [SQLx](https://crates.io/crates/sqlx) 0.8: acesso ao PostgreSQL e migrações
- PostgreSQL 16 (imagem `postgres:16` em `docker-compose.yml`)
- jwt-simple 0.12: emissão e verificação do JWT de sessão (HS256)
- password-auth 1.0: hash de senha com salt aleatório
- Tokio 1: runtime assíncrono
- rust_decimal 1: aritmética decimal exata para valores e quantidades
- chrono 0.4, uuid 1, serde 1: datas, identificadores e (de)serialização
- hmac 0.12 e sha2 0.10: token CSRF e derivação da chave dos cookies
- thiserror 2.0: tipos de erro
- tracing 0.1 e tracing-subscriber 0.3: logs
- Testes: proptest 1 (testes de propriedade) e tower 0.5 (chamadas ao router sem rede)

## Como executar

1. **Pré-requisitos**
   - Rust (cargo) 1.88 ou superior. Necessário para o Askama 0.15; o projeto foi desenvolvido com Rust 1.100.
   - Docker 20.10 ou superior com o plugin Compose v2 (comando `docker compose`).
   - Git.
   - Somente no Windows: veja a [nota de ambiente Windows](#nota-de-ambiente-windows).
2. **Crie o arquivo de ambiente** a partir do exemplo `.env.example`:

   ```bash
   cp .env.example .env
   ```

   O `.env.example` define `DATABASE_URL`, `JWT_SECRET` e `PORT` com valores fictícios. Troque `JWT_SECRET` por um segredo longo e aleatório. O arquivo `.env` está no `.gitignore` e não deve ser versionado.

   A aplicação lê as variáveis do ambiente do processo e não carrega o `.env` sozinha. Exporte-as antes de executar:

   ```bash
   # Linux/macOS (bash)
   set -a; source .env; set +a
   ```

   ```powershell
   # Windows (PowerShell)
   Get-Content .env | ForEach-Object { if ($_ -match '^\s*([^#=]+)=(.*)$') { Set-Item "env:$($Matches[1].Trim())" $Matches[2] } }
   ```

3. **Suba o banco** PostgreSQL com Docker:

   ```bash
   docker compose up -d
   ```

   Isso inicia o contêiner `rustyield-db` na porta `5432`, com usuário, senha e banco `rustyield`, compatível com a `DATABASE_URL` do `.env.example`.
4. **Aplique as migrações.** A aplicação executa as migrações de `migrations/` automaticamente ao iniciar, então este passo é opcional. Para aplicá-las manualmente, instale a CLI (`cargo install sqlx-cli --no-default-features --features postgres,rustls`) e rode:

   ```bash
   sqlx migrate run
   ```

5. **Inicie o servidor**:

   ```bash
   cargo run
   ```

   O servidor escuta em todas as interfaces na porta definida em `PORT` (padrão do exemplo: `3000`). Acesse <http://localhost:3000>. Sem sessão, você é redirecionado para `/login`; crie uma conta em `/cadastro`.

### Rotas

| Rota | Método | Descrição |
| --- | --- | --- |
| `/` | GET | Dashboard (filtros e ordenação por parâmetros de consulta) |
| `/cadastro` | GET, POST | Cadastro de usuário |
| `/login` | GET, POST | Login |
| `/logout` | POST | Logout |
| `/ativos/novo` | GET | Formulário de novo ativo |
| `/ativos` | POST | Cadastra ativo |
| `/ativos/{id}/editar` | GET | Formulário de edição |
| `/ativos/{id}` | POST | Atualiza ativo |
| `/ativos/{id}/excluir` | POST | Exclui ativo |
| `/static/estilo.css` | GET | Folha de estilo |

## Melhorias implementadas

- **Dados completos por ativo.** Cada ativo guarda tipo, quantidade, preço médio, valor unitário atual e data de aquisição. Uma migração adiciona esses campos aos ativos existentes com valores padrão.
- **Valores decimais exatos.** Dinheiro e quantidades usam `rust_decimal` e colunas decimais no banco, sem ponto flutuante. O arredondamento a 2 casas acontece somente na apresentação.
- **Dashboard com totais.** Mostra valor investido, valor atual, resultado em reais e em percentual e a participação de cada tipo de ativo. Resultado negativo usa cor e sinal distintos, e carteira vazia não gera divisão por zero.
- **Filtro e ordenação.** A lista aceita filtro por tipo e ordenação por nome, valor da posição ou resultado percentual. Valores inválidos são ignorados com aviso.
- **Formulários de cadastro e edição.** Os erros de todos os campos aparecem juntos e os valores digitados são preservados. A validação roda sempre no servidor, inclusive para nome duplicado na mesma carteira.
- **Números no padrão brasileiro.** Um parser aceita vírgula ou ponto e rejeita formatos ambíguos como `1.234,56`. Um formatador exibe `R$ 1.234,50`, e o ciclo formatar e interpretar é coberto por testes de propriedade.
- **Isolamento entre usuários.** Todas as consultas de ativos filtram pelo usuário da sessão. Acessar o ativo de outra pessoa retorna o mesmo 404 de um ativo inexistente.
- **Proteção CSRF.** Cadastro, edição e exclusão exigem um token ligado à sessão (veja [Segurança](#segurança)).
- **Falha rápida na configuração.** Variável ausente ou porta inválida encerram o processo com código diferente de zero e uma mensagem com o nome da variável.
- **Suíte de testes ampliada.** Testes unitários, de propriedade e de integração contra um PostgreSQL real.

## Segurança

- **Sessão.** JWT HS256 assinado com `JWT_SECRET`, válido por 24 horas, guardado em cookie assinado `HttpOnly` com `SameSite`.
- **Senhas.** Gravadas apenas como hash com salt aleatório.
- **SQL.** Consultas parametrizadas com SQLx.
- **CSRF.** O token é o HMAC-SHA256 de `sub` e `iat` do JWT da sessão, usando `JWT_SECRET` como chave, codificado em hexadecimal (64 caracteres). Ele é enviado em um campo oculto `csrf_token` nos formulários de cadastro, edição e exclusão de ativos. No envio, o servidor recalcula o token a partir da sessão e o compara com o recebido em tempo constante. Token ausente ou diferente resulta em resposta `403` (acesso negado), sem alterar dados, e o evento é registrado no log.

## Testes

Comando:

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

Resultado esperado: todos os testes terminam com `test result: ok.` e `cargo test` encerra com código de saída 0. Nenhuma etapa manual adicional é necessária, pois o esquema do banco de teste é preparado pelos próprios testes.

> **Banco de teste indisponível:** se o PostgreSQL de teste não estiver acessível, os testes de integração **falham** com código de saída diferente de zero e uma mensagem de falha de conexão com o banco. Eles nunca são reportados como aprovados.

## Aprendizados

- **Decimais em vez de ponto flutuante.** Usar `rust_decimal` evita erros de arredondamento em somas e percentuais. Aprendi a adiar o arredondamento para a apresentação.
- **Testes de propriedade encontram casos que eu não imaginaria.** Invariantes como "a soma dos totais por tipo é igual ao total atual" e "a ordem dos ativos não altera os totais" foram verificadas com `proptest` em muitos casos gerados.
- **Camada de repositório atrás de um trait.** Isolar o acesso ao banco permitiu testar rotas sem rede e manter os testes de integração para o PostgreSQL real.
- **Autenticação exige cuidado nos detalhes.** Mensagem única para usuário ou senha inválidos, comparação do token CSRF em tempo constante e 404 idêntico para ativo alheio ou inexistente evitam vazar informação.
- **Templates verificados na compilação.** Com o Askama, erro em um campo do template aparece em `cargo build`, não em execução.

## Solução de problemas

| Sintoma | Causa provável | Ação |
| --- | --- | --- |
| `Erro ao abrir a porta ...` (endereço em uso) | Outro processo já usa a porta de `PORT`. | Altere `PORT` no `.env` e exporte novamente, ou encerre o outro processo. |
| `Erro ao conectar ao banco de dados` | O contêiner do PostgreSQL não está em execução ou `DATABASE_URL` está incorreta. | Rode `docker compose up -d`, confira com `docker compose ps` e revise usuário, senha, host, porta e nome do banco na `DATABASE_URL`. |
| Erros de tabela ou coluna inexistente (por exemplo, `relation "..." does not exist`) | Migrações não aplicadas. | Reinicie com `cargo run` (aplica as migrações ao iniciar) ou rode `sqlx migrate run`. Se a mensagem for `Erro ao executar as migrações`, leia o detalhe impresso. |
| `Erro de configuração: variável de ambiente X ausente ou vazia` | `DATABASE_URL`, `JWT_SECRET` ou `PORT` não está definida no ambiente do processo. | Crie o `.env` a partir do `.env.example` e exporte as variáveis na mesma sessão do terminal antes do `cargo run`. |
| `porta inválida` | `PORT` não é um inteiro entre 1 e 65535. | Corrija o valor de `PORT`. |
| `cargo test` falha com erro de conexão | O banco de teste não está acessível ou `TEST_DATABASE_URL` não aponta para ele. | Suba o banco, crie `rustyield_test` e defina `TEST_DATABASE_URL`, como descrito em [Testes](#testes). |
| Erro de CSRF (403 "Acesso negado") ao enviar formulário | Sessão expirada ou formulário aberto antes de um novo login. | Entre novamente e reabra o formulário. |

### Nota de ambiente Windows

A dependência `jwt-simple` compila o `boring-sys` (BoringSSL), que no Windows exige:

- Visual Studio Build Tools com a carga de trabalho "Desenvolvimento para desktop com C++";
- CMake;
- NASM;
- LLVM (para o `libclang`), com `LIBCLANG_PATH` apontando para o diretório `bin` da instalação, se necessário.

Todos devem estar no `PATH` antes de `cargo build`. Sem eles, a compilação falha ao construir o `boring-sys`.
