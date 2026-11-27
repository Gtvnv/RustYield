# Requirements Document

## Introduction

RustYield é uma aplicação web fullstack de carteira de investimentos escrita em Rust. O projeto parte de uma base de referência que oferece cadastro e autenticação de usuários (cookies e JWT), criação, listagem e atualização de ativos (nome e valor unitário), páginas HTML renderizadas com Askama, rotas Axum organizadas, PostgreSQL acessado com SQLx, banco executado via Docker e testes das operações principais.

Esta especificação descreve a evolução dessa base: dashboard aprimorado, formulários de cadastro e edição de ativos, novos dados por investimento (tipo, quantidade, preço médio e data de aquisição), cálculo do valor total da carteira, validações com mensagens de erro claras, novos testes e documentação completa em um README.md. O código base é recriado no workspace a partir do repositório de referência e depois evoluído.

## Glossary

- **Sistema**: A aplicação web RustYield, composta pelo servidor Axum, pelas páginas Askama e pelo banco PostgreSQL.
- **Usuario**: Pessoa cadastrada que acessa a carteira com nome de usuário e senha.
- **Visitante**: Pessoa que acessa o Sistema sem sessão autenticada válida.
- **Sessao**: Estado autenticado do Usuario, representado por um cookie contendo um JWT assinado.
- **Ativo**: Registro de investimento pertencente a um Usuario, com nome, tipo, quantidade, preço médio, valor unitário atual e data de aquisição.
- **Tipo_de_Ativo**: Classificação do Ativo. Valores aceitos: Acao, FII, RendaFixa, Cripto, ETF e Outro.
- **Carteira**: Conjunto de Ativos de um Usuario.
- **Valor_Total_Investido**: Soma de (quantidade × preço médio) de todos os Ativos da Carteira.
- **Valor_Total_Atual**: Soma de (quantidade × valor unitário atual) de todos os Ativos da Carteira.
- **Resultado**: Diferença entre Valor_Total_Atual e Valor_Total_Investido, em valor absoluto e em percentual do Valor_Total_Investido.
- **Dashboard**: Página HTML principal que apresenta o resumo da Carteira e a lista de Ativos.
- **Formulario_de_Ativo**: Página HTML com formulário para cadastrar ou editar um Ativo.
- **Validador**: Componente do Sistema que verifica os dados recebidos antes de persisti-los.
- **Repositorio**: Componente do Sistema que acessa o PostgreSQL por meio do SQLx.
- **Parser_Numerico**: Componente do Sistema que converte texto digitado em número decimal.
- **Formatador_Monetario**: Componente do Sistema que converte número decimal em texto monetário no padrão brasileiro.
- **Migracao**: Script SQL versionado que altera o esquema do banco.
- **README**: Arquivo README.md na raiz do repositório.

## Requirements

### Requirement 1: Recriar a base do projeto

**User Story:** Como desenvolvedor, quero recriar a base do projeto de referência no workspace, para que eu possa evoluí-la como projeto próprio.

#### Acceptance Criteria

1. THE Sistema SHALL ser um projeto Cargo que compila sem erros com `cargo build` e inclui as dependências Axum, Askama, SQLx para PostgreSQL, JWT, hash de senha e tracing, além de ao menos 1 teste automatizado executável com `cargo test`.
2. THE Sistema SHALL organizar o código em módulos separados para rotas, autenticação, modelos, Repositorio e tratamento de erros, sendo cada módulo um arquivo ou diretório distinto dentro do código-fonte.
3. THE Sistema SHALL manter as Migracoes em um diretório versionado, com um arquivo por Migracao nomeado com prefixo de data e hora (timestamp) que determina a ordem de aplicação cronológica crescente.
4. WHEN o Sistema inicia com as variáveis de ambiente de URL do banco, segredo do JWT e porta definidas, THE Sistema SHALL ler esses 3 valores e usá-los na configuração.
5. IF, durante a sequência de inicialização do Sistema, alguma das variáveis de ambiente de URL do banco, segredo do JWT ou porta estiver ausente ou vazia, THEN THE Sistema SHALL encerrar a inicialização com código de saída diferente de zero e emitir uma mensagem de erro indicando o nome da variável ausente, sem iniciar o servidor.
6. IF a variável de ambiente da porta contiver um valor que não seja um inteiro entre 1 e 65535, THEN THE Sistema SHALL encerrar a inicialização com código de saída diferente de zero e emitir uma mensagem de erro indicando que a porta é inválida.
7. THE Sistema SHALL fornecer um arquivo de composição Docker que, ao ser executado com `docker compose up`, inicia 1 serviço PostgreSQL de desenvolvimento acessível na máquina local e compatível com a URL do banco de exemplo documentada.
8. THE Sistema SHALL listar no arquivo de exclusão do controle de versão (`.gitignore`) o diretório de artefatos de build e os arquivos de segredos (arquivo `.env`), e SHALL fornecer um arquivo de exemplo de variáveis de ambiente sem valores secretos reais para versionamento.

### Requirement 2: Cadastro de usuários

**User Story:** Como Visitante, quero criar uma conta, para que eu tenha uma carteira própria.

#### Acceptance Criteria

1. WHEN um Visitante envia nome de usuário com 3 a 32 caracteres e senha com 8 a 128 caracteres, THE Sistema SHALL criar o Usuario com a senha armazenada apenas como hash.
2. IF o nome de usuário enviado já existe, comparado sem diferenciar maiúsculas de minúsculas, THEN THE Sistema SHALL rejeitar o cadastro, não criar nenhum Usuario, exibir a mensagem "Nome de usuário já está em uso" e manter o formulário preenchido, exceto a senha.
3. IF o nome de usuário tem menos de 3 ou mais de 32 caracteres, THEN THE Validador SHALL rejeitar o cadastro, não criar nenhum Usuario e exibir mensagem que informa o intervalo permitido de 3 a 32 caracteres.
4. IF a senha tem menos de 8 ou mais de 128 caracteres, THEN THE Validador SHALL rejeitar o cadastro, não criar nenhum Usuario e exibir mensagem que informa o intervalo permitido de 8 a 128 caracteres.
5. WHEN o cadastro é concluído, THE Sistema SHALL redirecionar o Visitante para a página de login em até 2 segundos.
6. IF a criação do Usuario falha por erro interno, THEN THE Sistema SHALL não persistir nenhum Usuario parcial, exibir mensagem indicando falha temporária no cadastro e manter o formulário preenchido, exceto a senha.

### Requirement 3: Autenticação e sessão

**User Story:** Como Usuario, quero entrar e sair da aplicação com segurança, para que apenas eu acesse minha carteira.

#### Acceptance Criteria

1. WHEN um Usuario envia credenciais corretas, THE Sistema SHALL criar uma Sessao com JWT assinado em cookie e redirecionar para o Dashboard em até 2 segundos.
2. IF as credenciais enviadas estão incorretas, THEN THE Sistema SHALL manter o Visitante na página de login, não criar Sessao, não definir cookie de Sessao e exibir a mensagem "Usuário ou senha inválidos", com o mesmo texto e sem indicar qual dos dois está errado, seja usuário inexistente ou senha incorreta.
3. IF um Visitante envia o formulário de login e o usuário ou a senha enviados estão vazios ou excedem 256 caracteres, THEN THE Sistema SHALL rejeitar o envio sem criar Sessao e exibir a mesma mensagem "Usuário ou senha inválidos".
4. WHEN um Usuario solicita sair, THE Sistema SHALL remover o cookie da Sessao e redirecionar para a página de login.
5. WHEN uma requisição reutiliza o cookie removido após o Usuario sair, THE Sistema SHALL tratar a requisição como de um Visitante.
6. IF um Visitante acessa uma página protegida, THEN THE Sistema SHALL redirecionar o Visitante para a página de login sem exibir nenhum conteúdo da página protegida.
7. IF o JWT da Sessao está expirado, ausente, malformado ou com assinatura inválida, THEN THE Sistema SHALL tratar a requisição como de um Visitante.
8. THE Sistema SHALL definir o cookie da Sessao com os atributos HttpOnly e SameSite=Lax ou SameSite=Strict.
9. THE Sistema SHALL definir a expiração do JWT em exatamente 24 horas (86.400 segundos) a partir da emissão e definir a expiração do cookie da Sessao com o mesmo instante.

### Requirement 4: Dados do ativo

**User Story:** Como Usuario, quero registrar dados completos de cada investimento, para que eu acompanhe o desempenho da minha carteira.

#### Acceptance Criteria

1. WHEN o Usuario cria ou atualiza um Ativo com dados válidos, THE Sistema SHALL armazenar para o Ativo: identificador, Usuario proprietário, nome, Tipo_de_Ativo, quantidade, preço médio, valor unitário atual, data de aquisição, data de criação e data de atualização.
2. THE Repositorio SHALL armazenar valores monetários com precisão decimal exata de até 2 casas decimais e quantidades com precisão decimal exata de até 8 casas decimais, sem uso de ponto flutuante binário.
3. WHEN a Migracao é executada, THE Sistema SHALL adicionar os novos campos a cada Ativo existente com os valores padrão: Tipo_de_Ativo igual a Outro, quantidade igual a 1, preço médio igual ao valor unitário atual e data de aquisição igual à data de execução da Migracao.
4. IF a Migracao falhar em qualquer Ativo, THEN THE Sistema SHALL reverter todas as alterações da Migracao, preservar os dados existentes dos Ativos sem alteração e informar a falha ao executor.
5. WHEN o Usuario cria um Ativo, THE Sistema SHALL associar o Ativo ao Usuario autenticado que o criou.
6. IF o Usuario informa um nome com mais de 100 caracteres, nome vazio ou composto apenas de espaços, quantidade menor ou igual a 0 ou maior que 999.999.999,99999999, ou valor monetário menor que 0,01 ou maior que 999.999.999,99, THEN THE Sistema SHALL rejeitar a operação, informar o campo inválido e manter o Ativo inalterado.
7. IF o Usuario cria ou renomeia um Ativo com nome igual ao de outro Ativo da sua Carteira, desconsiderando diferença entre maiúsculas e minúsculas e espaços nas extremidades, THEN THE Sistema SHALL rejeitar a operação, informar que o nome já existe e manter o Ativo inalterado.
8. WHERE dois Usuarios diferentes possuem Ativos, THE Sistema SHALL permitir que ambos usem o mesmo nome de Ativo em suas respectivas Carteiras.

### Requirement 5: Cadastrar ativo

**User Story:** Como Usuario, quero cadastrar um ativo por formulário, para que ele passe a compor minha carteira.

#### Acceptance Criteria

1. WHEN um Usuario autenticado acessa a página de novo ativo, THE Sistema SHALL exibir o Formulario_de_Ativo com os campos nome, Tipo_de_Ativo, quantidade, preço médio, valor unitário atual e data de aquisição, todos obrigatórios e vazios, com o Tipo_de_Ativo apresentado como lista de seleção contendo todos os valores aceitos.
2. WHEN um Usuario envia o Formulario_de_Ativo com todos os campos válidos, THE Sistema SHALL persistir o Ativo na Carteira do Usuario, redirecionar para o Dashboard e exibir mensagem de sucesso indicando que o ativo foi cadastrado, em até 2 segundos após o envio.
3. IF o nome do Ativo está vazio, contém apenas espaços em branco ou tem mais de 100 caracteres (após remover espaços no início e no fim), THEN THE Validador SHALL rejeitar o envio com mensagem no campo nome indicando o motivo (obrigatório ou limite de 100 caracteres).
4. IF a quantidade está vazia, não é numérica, é menor ou igual a zero ou é maior que 999.999.999,99999999, THEN THE Validador SHALL rejeitar o envio com mensagem no campo quantidade indicando o intervalo permitido.
5. IF o preço médio ou o valor unitário atual está vazio, não é numérico, é menor ou igual a zero ou é maior que 999.999.999,99, THEN THE Validador SHALL rejeitar o envio com mensagem no campo correspondente indicando o intervalo permitido.
6. IF a data de aquisição está vazia, não é uma data válida ou é posterior à data atual, THEN THE Validador SHALL rejeitar o envio com mensagem no campo data indicando o motivo.
7. IF o Tipo_de_Ativo está vazio ou não pertence aos valores aceitos, THEN THE Validador SHALL rejeitar o envio com mensagem no campo tipo.
8. IF o nome informado é igual, sem diferenciar maiúsculas de minúsculas, ao nome de outro Ativo já existente na Carteira do Usuario, THEN THE Sistema SHALL rejeitar o envio com a mensagem "Já existe um ativo com este nome na sua carteira" no campo nome, sem persistir o Ativo.
9. IF o envio é rejeitado por qualquer critério de validação, THEN THE Sistema SHALL reexibir o Formulario_de_Ativo com os valores informados preservados, exibir simultaneamente, em um único reenvio do formulário, as mensagens de erro de todos os campos inválidos e a mensagem de nome duplicado quando aplicável, e manter a Carteira do Usuario inalterada.
10. IF ocorre falha ao persistir o Ativo, THEN THE Sistema SHALL reexibir o Formulario_de_Ativo com os valores informados preservados e exibir mensagem de erro geral indicando que o cadastro não foi concluído e que o Usuario pode tentar novamente, sem criar Ativo parcial na Carteira.

### Requirement 6: Editar ativo

**User Story:** Como Usuario, quero editar um ativo existente, para que eu mantenha seus dados atualizados.

#### Acceptance Criteria

1. WHEN um Usuario autenticado acessa a página de edição de um Ativo da própria Carteira, THE Sistema SHALL exibir o Formulario_de_Ativo com todos os campos preenchidos com os valores atualmente armazenados do Ativo, em até 2 segundos.
2. WHEN um Usuario envia a edição com dados válidos, THE Sistema SHALL persistir os novos valores do Ativo, definir a data de atualização com a data e hora do servidor no momento do envio, preservar a data de criação e redirecionar para o Dashboard com mensagem de sucesso.
3. WHEN um Usuario envia a edição, THE Validador SHALL aplicar as mesmas regras de validação, limites de tamanho e intervalos numéricos do cadastro de Ativo.
4. IF o envio da edição contém dados inválidos, THEN THE Sistema SHALL reexibir o Formulario_de_Ativo com os valores informados pelo Usuario, exibir uma mensagem de erro indicando o motivo junto a cada campo inválido e manter os dados armazenados do Ativo inalterados.
5. IF o Ativo solicitado não existe na Carteira do Usuario, THEN THE Sistema SHALL responder com status 404 e página de erro com a mensagem "Ativo não encontrado", sem alterar nenhum dado armazenado.
6. IF um Usuario tenta acessar ou editar um Ativo de outra Carteira, THEN THE Sistema SHALL responder com status, página de erro e mensagem idênticos aos do critério 5, sem revelar a existência do Ativo e sem alterar nenhum dado armazenado.
7. IF a persistência da edição falha por erro interno, THEN THE Sistema SHALL manter os dados armazenados do Ativo inalterados, reexibir o Formulario_de_Ativo com os valores informados e exibir uma mensagem de erro indicando que a edição não foi salva.

### Requirement 7: Listar e excluir ativos

**User Story:** Como Usuario, quero listar e remover ativos, para que minha carteira reflita apenas o que eu possuo.

#### Acceptance Criteria

1. WHEN um Usuario autenticado acessa o Dashboard, THE Sistema SHALL listar somente os Ativos da Carteira desse Usuario, ordenados por nome em ordem alfabética crescente, sem incluir Ativos de outros Usuarios nem Ativos já excluídos.
2. WHEN o Dashboard lista um Ativo, THE Dashboard SHALL exibir para esse Ativo: nome, Tipo_de_Ativo, quantidade, preço médio, valor unitário atual, valor atual da posição e Resultado da posição em percentual, com o percentual exibido com 2 casas decimais.
3. IF o valor unitário atual de um Ativo não está disponível, THEN THE Dashboard SHALL exibir um indicador de valor indisponível no valor unitário atual, no valor atual da posição e no Resultado da posição desse Ativo, e SHALL continuar exibindo os demais Ativos e campos.
4. WHEN um Usuario confirma a exclusão de um Ativo da própria Carteira, THE Sistema SHALL remover o Ativo da Carteira, redirecionar o Usuario para o Dashboard e exibir uma mensagem de sucesso indicando que o Ativo foi excluído, e o Ativo removido SHALL deixar de aparecer na listagem.
5. IF um Usuario solicita excluir um Ativo que não pertence à própria Carteira ou que não existe, THEN THE Sistema SHALL responder com status 404 e manter inalterados todos os dados persistidos.
6. IF a exclusão de um Ativo da própria Carteira falha por erro interno, THEN THE Sistema SHALL manter o Ativo na Carteira, redirecionar para o Dashboard e exibir uma mensagem de erro indicando que a exclusão não foi realizada, e a lista de Ativos SHALL ser exibida normalmente, incluindo o Ativo cuja exclusão falhou.
7. WHEN um Usuario aciona a exclusão de um Ativo no Dashboard, THE Dashboard SHALL exibir uma solicitação de confirmação que identifica o nome do Ativo e SHALL enviar a exclusão somente após o Usuario confirmar.
8. IF o Usuario cancela a solicitação de confirmação de exclusão, THEN THE Dashboard SHALL manter o Ativo na Carteira e não enviar nenhuma requisição de exclusão.
9. WHILE a Carteira do Usuario não contém Ativos, THE Dashboard SHALL exibir uma mensagem orientando o cadastro do primeiro Ativo, com um link que direciona ao Formulario_de_Ativo, e SHALL NOT exibir a lista de Ativos.

### Requirement 8: Cálculo do valor da carteira

**User Story:** Como Usuario, quero ver o valor total da minha carteira, para que eu saiba quanto investi e quanto tenho hoje.

#### Acceptance Criteria

1. WHEN o Usuario abre a visualização da Carteira, THE Sistema SHALL calcular o Valor_Total_Investido como a soma de (quantidade × preço médio) de todos os Ativos da Carteira, usando precisão decimal sem arredondamento intermediário.
2. WHEN o Usuario abre a visualização da Carteira, THE Sistema SHALL calcular o Valor_Total_Atual como a soma de (quantidade × valor unitário atual) de todos os Ativos da Carteira, usando precisão decimal sem arredondamento intermediário.
3. WHEN o Valor_Total_Investido e o Valor_Total_Atual são calculados, THE Sistema SHALL calcular o Resultado em valor absoluto como Valor_Total_Atual menos Valor_Total_Investido, podendo ser negativo.
4. WHILE o Valor_Total_Investido é maior que zero, THE Sistema SHALL calcular o Resultado em percentual como (Resultado em valor absoluto dividido pelo Valor_Total_Investido) × 100, apresentado com 2 casas decimais.
5. WHILE a Carteira não contém Ativos, THE Sistema SHALL apresentar Valor_Total_Investido, Valor_Total_Atual e Resultado (absoluto e percentual) iguais a zero.
6. WHEN o Valor_Total_Atual é calculado, THE Sistema SHALL calcular o total de cada Tipo_de_Ativo presente na Carteira e o percentual de participação de cada tipo como (total do tipo dividido pelo Valor_Total_Atual) × 100, apresentado com 2 casas decimais.
7. THE Sistema SHALL arredondar valores monetários a 2 casas decimais (meio para cima) somente na apresentação.
8. IF o valor unitário atual de um Ativo não está disponível, THEN THE Sistema SHALL excluir esse Ativo do Valor_Total_Atual, manter o Ativo no Valor_Total_Investido e apresentar uma indicação de que o Valor_Total_Atual está incompleto, identificando o Ativo afetado, e SHALL calcular normalmente o Resultado (absoluto e percentual) e os percentuais de participação por Tipo_de_Ativo com os dados disponíveis.
9. WHILE o Valor_Total_Atual é igual a zero, THE Sistema SHALL apresentar o percentual de participação de cada Tipo_de_Ativo como zero.
10. FOR ALL Carteiras, a soma dos totais por Tipo_de_Ativo SHALL ser igual ao Valor_Total_Atual antes do arredondamento de apresentação (propriedade invariante).
11. FOR ALL Carteiras, a ordem dos Ativos SHALL NOT alterar os totais calculados (propriedade de confluência).

### Requirement 9: Dashboard aprimorado

**User Story:** Como Usuario, quero um dashboard claro, para que eu entenda o estado da carteira de relance.

#### Acceptance Criteria

1. WHEN um Usuario autenticado acessa o Dashboard, THE Sistema SHALL exibir cartões com Valor_Total_Investido, Valor_Total_Atual e Resultado, sendo o Resultado apresentado em valor monetário e em percentual com 2 casas decimais, e o Dashboard SHALL concluir a exibição dos cartões em até 3 segundos para uma Carteira de até 500 Ativos.
2. IF a Carteira do Usuario não possui nenhum Ativo ou o Valor_Total_Investido é igual a zero, THEN THE Dashboard SHALL exibir R$ 0,00 nos valores, exibir 0,00% no percentual do Resultado e exibir uma mensagem indicando que a Carteira está vazia, sem exibir erro de divisão por zero.
3. WHILE o Resultado é negativo, THE Dashboard SHALL exibir o Resultado com cor e sinal "−" (menos) distintos dos usados para Resultado positivo, de modo que a distinção não dependa apenas da cor.
4. WHEN o Dashboard é exibido para uma Carteira com ao menos 1 Ativo, THE Dashboard SHALL exibir a distribuição da Carteira por Tipo_de_Ativo com o percentual de cada tipo com 2 casas decimais, calculado sobre o Valor_Total_Atual, listando somente os tipos com ao menos 1 Ativo.
5. WHERE o parâmetro de consulta de tipo é informado com um Tipo_de_Ativo válido, THE Dashboard SHALL listar somente os Ativos do Tipo_de_Ativo informado.
6. IF o parâmetro de consulta de tipo é informado com um valor que não corresponde a um Tipo_de_Ativo existente, THEN THE Dashboard SHALL ignorar o filtro, listar todos os Ativos e exibir uma mensagem indicando que o tipo informado é inválido.
7. WHERE o parâmetro de consulta de ordenação é informado com um dos valores válidos (nome, valor atual da posição ou resultado percentual), THE Dashboard SHALL ordenar os Ativos de forma crescente pelo critério informado, sendo a ordenação por nome insensível a maiúsculas/minúsculas e a ordenação pelos demais critérios numérica.
8. IF o parâmetro de consulta de ordenação é informado com um valor diferente de nome, valor atual da posição ou resultado percentual, THEN THE Dashboard SHALL listar os Ativos na ordenação padrão por nome crescente e exibir uma mensagem indicando que o critério de ordenação é inválido.
9. THE Dashboard SHALL formatar valores monetários no padrão brasileiro (R$ 1.234,56), com ponto como separador de milhar, vírgula como separador decimal e exatamente 2 casas decimais.
10. THE Dashboard SHALL exibir o nome do Usuario autenticado e um controle para sair.
11. WHEN o Usuario aciona o controle para sair, THE Sistema SHALL encerrar a sessão do Usuario e redirecioná-lo para a tela de login em até 2 segundos.
12. THE Dashboard SHALL exibir o conteúdo sem rolagem horizontal e sem sobreposição ou truncamento de texto em telas com largura de 360 a 1920 pixels.

### Requirement 10: Validação e mensagens de erro

**User Story:** Como Usuario, quero mensagens de erro claras, para que eu saiba corrigir o que enviei de errado.

#### Acceptance Criteria

1. WHEN o Sistema recebe o envio de um formulário, THE Validador SHALL executar no servidor todas as regras de validação, independentemente de validações no navegador.
2. IF um campo numérico do Formulario_de_Ativo recebe um valor que não representa número (após remoção de espaços no início e no fim), THEN THE Validador SHALL rejeitar o envio, preservar os valores digitados nos demais campos e exibir, junto ao campo correspondente, mensagem indicando que o valor deve ser numérico.
3. THE Sistema SHALL aceitar vírgula ou ponto como separador decimal nos campos numéricos do Formulario_de_Ativo, interpretando "1,5" e "1.5" como o mesmo valor 1,5.
4. IF um campo numérico do Formulario_de_Ativo contém mais de um separador, seja de milhar ou decimal (por exemplo "1,2,3", "1.2,3", "1.234,56" ou "1,234.56"), THEN THE Validador SHALL rejeitar o envio com mensagem junto ao campo correspondente indicando formato numérico inválido.
5. IF ocorre um erro interno do servidor, THEN THE Sistema SHALL responder com status 500, exibir ao Usuario mensagem genérica que não contém detalhes técnicos (como pilha de chamadas, caminhos de arquivo ou texto de exceção) e registrar o detalhe técnico no log.
6. IF uma rota inexistente é acessada, THEN THE Sistema SHALL responder com status 404 e página de erro em HTML contendo mensagem indicando que a página não foi encontrada e um link para a página inicial.
7. THE Sistema SHALL escrever todas as mensagens exibidas ao Usuario em português do Brasil.
8. IF a quantidade informada excede 12 dígitos inteiros ou 8 casas decimais, THEN THE Validador SHALL rejeitar o envio, preservar os valores digitados nos demais campos e exibir mensagem junto ao campo quantidade indicando os limites de 12 dígitos inteiros e 8 casas decimais.

### Requirement 11: Segurança das requisições

**User Story:** Como Usuario, quero que meus dados estejam protegidos, para que ninguém altere minha carteira sem autorização.

#### Acceptance Criteria

1. WHEN o Sistema renderiza em HTML qualquer texto informado pelo Usuario (como o nome de um Ativo), THE Sistema SHALL escapar os caracteres `<`, `>`, `&`, `"` e `'` de modo que sejam exibidos como texto literal e nunca interpretados como marcação ou script.
2. THE Repositorio SHALL executar todas as operações de banco de dados com consultas parametrizadas, sem concatenar valores informados pelo Usuario ao texto da consulta SQL.
3. WHEN uma consulta ou alteração de Ativo é solicitada, THE Sistema SHALL limitar a operação aos Ativos pertencentes ao Usuario da Sessao.
4. IF uma requisição referencia um Ativo que pertence a outro Usuario ou que não existe, THEN THE Sistema SHALL rejeitar a requisição com a mesma resposta de recurso não encontrado nos dois casos e SHALL manter inalterados os dados do Ativo.
5. WHEN o Sistema armazena a senha de um Usuario, THE Sistema SHALL gravar somente o hash da senha, gerado com algoritmo de hash adaptativo e salt aleatório exclusivo de cada senha, e SHALL NOT gravar a senha em texto puro.
6. IF a variável de ambiente do segredo do JWT está ausente ou vazia na inicialização, THEN THE Sistema SHALL encerrar a inicialização com código de saída diferente de zero, SHALL exibir mensagem de erro que informa o nome da variável ausente e SHALL NOT aceitar nenhuma requisição.
7. IF uma requisição de alteração (cadastro, edição ou exclusão de Ativo) não contém token anti-CSRF ou contém token diferente do associado à Sessao, THEN THE Sistema SHALL rejeitar a requisição com erro de acesso negado, SHALL manter inalterados os dados do Ativo e SHALL registrar o evento de rejeição.

### Requirement 12: Testes automatizados

**User Story:** Como desenvolvedor, quero uma suíte de testes, para que eu evolua o projeto com segurança.

#### Acceptance Criteria

1. THE Sistema SHALL incluir ao menos um teste unitário para cada uma das quatro fórmulas: Valor_Total_Investido, Valor_Total_Atual, Resultado e total por Tipo_de_Ativo, cobrindo os casos de Carteira vazia, um Ativo, vários Ativos de Tipos_de_Ativo diferentes e Resultado negativo.
2. THE Sistema SHALL incluir, para cada regra de validação dos Requirements 2 e 5, ao menos um teste unitário do Validador com entrada válida e ao menos um com entrada inválida, e cada teste de entrada inválida SHALL verificar que o erro retornado identifica o campo rejeitado.
3. THE Sistema SHALL incluir testes de integração, executados contra um PostgreSQL de teste, para as rotas de cadastro, login, logout, criação, listagem, edição e exclusão de Ativos, cobrindo ao menos um caso de sucesso e um caso de falha por rota.
4. THE Sistema SHALL incluir testes que verificam que um Usuario A não consegue listar, editar nem excluir Ativos da Carteira de um Usuario B, e que cada tentativa não altera os dados do Usuario B.
5. THE Sistema SHALL incluir testes de propriedade para as propriedades invariante e de confluência do Requirement 8, cada um executando ao menos 100 casos gerados aleatoriamente.
6. THE Sistema SHALL incluir testes de propriedade que verificam que, para valores monetários de 0,00 a 999.999.999,99 com duas casas decimais, formatar no padrão brasileiro e converter de volta produz o valor original (round-trip), com ao menos 100 casos gerados aleatoriamente.
7. WHEN o comando de testes do Cargo é executado com o PostgreSQL de teste disponível, THE Sistema SHALL executar todos os testes sem etapas manuais adicionais, preparar o esquema do banco de teste antes dos testes de integração e finalizar com código de saída 0 se todos os testes passarem.
8. IF o PostgreSQL de teste está indisponível quando o comando de testes do Cargo é executado, THEN THE Sistema SHALL falhar os testes de integração com código de saída diferente de 0 e uma mensagem indicando a falha de conexão com o banco, sem reportá-los como aprovados.

### Requirement 13: Interpretação e formatação de valores

**User Story:** Como Usuario, quero digitar e ler valores no formato brasileiro, para que eu não precise converter números.

#### Acceptance Criteria

1. WHEN um valor numérico é enviado no Formulario_de_Ativo, THE Parser_Numerico SHALL converter o texto em número decimal, aceitando vírgula ou ponto como único separador decimal, sem separador de milhar e sem prefixo "R$", e espaços nas extremidades, com valor entre 0,00 e 999.999.999,99 e no máximo 2 casas decimais.
2. IF o texto enviado estiver vazio, contiver caracteres não numéricos (exceto ponto, vírgula e espaços nas extremidades), tiver mais de um separador (de milhar ou decimal), tiver mais de 2 casas decimais, for negativo ou exceder 999.999.999,99, THEN THE Parser_Numerico SHALL rejeitar o texto, retornar um erro indicando o motivo da rejeição e manter inalterado o valor previamente armazenado no Formulario_de_Ativo.
3. WHEN um número decimal entre 0,00 e 999.999.999,99 é enviado ao Formatador_Monetario, THE Formatador_Monetario SHALL retornar o texto com prefixo "R$" seguido de um espaço, ponto como separador de milhar, vírgula decimal e exatamente 2 casas decimais (exemplo: 1234.5 resulta em "R$ 1.234,50").
4. WHEN o Parser_Numerico recebe texto gerado pelo Formatador_Monetario (fora dos campos do Formulario_de_Ativo), THE Parser_Numerico SHALL interpretar o prefixo "R$", o ponto como separador de milhar e a vírgula como separador decimal por meio de uma função de interpretação de texto formatado, distinta da usada nos campos do Formulario_de_Ativo.
5. FOR ALL valores decimais entre 0,00 e 999.999.999,99 com até 2 casas decimais, formatar, interpretar com a função de interpretação de texto formatado e formatar novamente SHALL produzir o mesmo texto (round-trip).

### Requirement 14: Documentação (README)

**User Story:** Como leitor do repositório, quero um README completo, para que eu entenda, execute e teste o projeto.

#### Acceptance Criteria

1. THE README SHALL descrever o que o projeto faz em uma seção de visão geral com 1 a 3 parágrafos, informando o problema que ele resolve e as suas funcionalidades principais.
2. THE README SHALL listar as tecnologias usadas em uma seção própria, com um item por tecnologia, contendo o nome e a versão (ou faixa de versões) utilizada no projeto.
3. THE README SHALL descrever, em uma lista numerada, os passos para executar o projeto, na seguinte ordem: (1) pré-requisitos com versões mínimas, (2) criação do arquivo de ambiente a partir do arquivo de exemplo, (3) subida do banco com Docker, (4) aplicação das Migracoes, (5) inicialização do servidor, com o endereço e a porta em que o servidor fica acessível.
4. THE README SHALL listar as melhorias implementadas em relação à base de referência em uma seção própria, com um item por melhoria e uma descrição de até 2 frases para cada.
5. THE README SHALL descrever como executar os testes, informando o comando exato, os pré-requisitos necessários (ex.: banco em execução) e o resultado esperado em caso de sucesso.
6. THE README SHALL conter uma seção de aprendizados com no mínimo 3 itens sobre o que foi aprendido durante o desenvolvimento.
7. THE README SHALL tratar o projeto como autoral, sem conter os termos "bootcamp", "desafio" ou o nome de qualquer instituição de ensino.
8. THE repositório SHALL conter um arquivo de exemplo de variáveis de ambiente com todas as variáveis exigidas pelo projeto, com valores fictícios e sem segredos reais, e THE README SHALL referenciar esse arquivo pelo nome nas instruções de execução.
9. IF uma etapa de execução do projeto falhar (ex.: porta em uso, banco indisponível, Migracoes não aplicadas), THEN THE README SHALL indicar, em uma seção de solução de problemas, a causa provável e a ação de correção para cada uma dessas falhas.

### Requirement 15: Fluxo de versionamento

**User Story:** Como desenvolvedor, quero um fluxo de versionamento seguro, para que as mudanças sejam rastreáveis.

#### Acceptance Criteria

1. WHERE o remoto `origin` do repositório pertence a github.com/Gtvnv/* e o projeto é novo (repositório pessoal recém-criado), THE projeto SHALL aceitar commits e push diretos na branch main durante o desenvolvimento.
2. IF o remoto `origin` do repositório não pertence a github.com/Gtvnv/*, THEN THE projeto SHALL rejeitar commits e push diretos na branch main e SHALL aceitar alterações somente por uma branch de trabalho integrada via Pull Request revisado e aprovado por pelo menos 1 humano.
3. WHEN uma alteração é iniciada em repositório fora da exceção do critério 1, THE projeto SHALL criar a branch de trabalho com um dos prefixos `feature/`, `fix/`, `hotfix/`, `chore/`, `refactor/`, `docs/` ou `test/`, seguido de descrição em kebab-case com no máximo 50 caracteres.
4. THE projeto SHALL proibir `push --force`, `reset --hard` e reescrita de histórico da branch main, inclusive nos repositórios cobertos pelo critério 1, exceto mediante pedido explícito do usuário, e essa autorização SHALL valer somente para a operação explicitamente solicitada, exigindo novo pedido explícito para cada operação subsequente semelhante.
5. IF um arquivo de ambiente contendo segredos reais (como `.env` e arquivos de credencial ou chave) estiver entre os arquivos a serem commitados, THEN THE projeto SHALL excluir esse arquivo do commit e SHALL sinalizar ao usuário que o arquivo foi excluído, mantendo o arquivo intacto no diretório de trabalho.
