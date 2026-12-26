<div align="center">

<img src="rary-icon.png" width="128" alt="Rary" />

<h1 align="center">Rary</h1>

<p align="center">
<a href="README.zh.md">简体中文</a> · <a href="../README.md">English</a> · <strong>Português (Brasil)</strong> · <a href="README.es.md">Español</a> · <a href="README.ru.md">Русский</a>
</p>

</div>

## Why

O recurso "Aplicativos e recursos" do Windows invoca o desinstalador de cada programa, que frequentemente deixa arquivos, chaves do Registro, serviços e atalhos. Ferramentas que combinam apenas pelo nome podem remover software alheio ou arquivos pessoais.

O Rary faz a varredura após o desinstalador terminar, registra a origem e a evidência de cada resíduo e guarda as remoções em quarentena local, permitindo desfazê-las.

## Funcionalidades

- **Desinstalação e limpeza de resíduos** — executa o desinstalador interno e procura arquivos, chaves do Registro, serviços e atalhos restantes; as remoções vão primeiro para a quarentena.
- **Remoção forçada** — limpa com base nos registros quando o desinstalador está ausente ou danificado.
- **Itens de inicialização** — visualizar, ativar/desativar, adicionar e excluir entradas de inicialização, com ícones e origem.
- **Rastreamento de instalação** — executa um instalador pelo Rary e registra os arquivos e chaves criados usando o Event Tracing do Windows (ETW), sem driver.
- **Assistente de IA** — consultas sobre programas, inicialização ou resíduos; usa o serviço integrado ou um endpoint compatível com OpenAI, com a chave no Gerenciador de Credenciais do Windows.
- **Interface** — português (Brasil), inglês, chinês simplificado, espanhol e russo; temas claro e escuro.

## Compilação

Requer a toolchain Rust (edição 2024).

```powershell
cd client
cargo build --release -p rid-app       # aplicativo desktop
cargo build --release -p rid-cli       # ferramenta de linha de comando
cargo test -p rid-core                 # testes unitários
```

O executável é gerado em `client/target/release/rid-app.exe`. Ele solicita elevação de administrador pelo manifesto para que os desinstaladores herdem esses privilégios.

## Estrutura do projeto

```
client/
  crates/rid-core/   varredura, regras de resíduos, quarentena, rastreamento ETW, desinstalação
  crates/rid-app/    interface nativa egui/eframe e manifesto de recursos do Windows
  crates/rid-cli/    ponto de entrada da linha de comando
server/              servidor opcional de regras e modelo de IA (Node.js)
```

## Servidor

Por padrão, o aplicativo se conecta ao serviço público integrado. Defina `RARY_SERVER` na compilação para apontar para sua própria instância; o código está em `server/`.

## Privacidade

Sem contas, estatísticas ou telemetria. A chave de IA fica no Gerenciador de Credenciais do Windows, nunca em arquivos de configuração.

## Licença

MIT — veja [LICENSE](../LICENSE).
