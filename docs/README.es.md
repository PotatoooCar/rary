<div align="center">

<img src="rary-icon.png" width="128" alt="Rary" />

<h1 align="center">Rary</h1>

<p align="center">
<a href="README.zh.md">简体中文</a> · <a href="../README.md">English</a> · <a href="README.pt.md">Português (Brasil)</a> · <strong>Español</strong> · <a href="README.ru.md">Русский</a>
</p>

</div>

## Why

La opción «Aplicaciones y características» de Windows invoca el desinstalador de cada programa, que suele dejar archivos, entradas del Registro, servicios y accesos directos. Las herramientas que comparan solo por nombre pueden eliminar software ajeno o archivos personales.

Rary analiza el sistema una vez terminado el desinstalador, registra el origen y la evidencia de cada resto y guarda las eliminaciones en una cuarentena local para poder revertirlas.

## Funciones

- **Desinstalación y limpieza de restos** — ejecuta el desinstalador integrado y busca archivos, claves del Registro, servicios y accesos directos restantes; las eliminaciones pasan primero a cuarentena.
- **Eliminación forzada** — limpia según los registros cuando el desinstalador falta o está dañado.
- **Elementos de inicio** — ver, activar/desactivar, añadir y eliminar entradas de inicio, con iconos y su origen.
- **Seguimiento de instalación** — ejecuta un instalador mediante Rary y registra los archivos y claves que crea usando el Event Tracing de Windows (ETW), sin controladores.
- **Asistente de IA** — consultas sobre programas, inicio o restos; funciona con el servicio integrado o un endpoint compatible con OpenAI, con la clave en el Administrador de Credenciales de Windows.
- **Interfaz** — español, inglés, chino simplificado, portugués de Brasil y ruso; temas claro y oscuro.

## Compilación

Requiere la toolchain de Rust (edición 2024).

```powershell
cd client
cargo build --release -p rid-app       # aplicación de escritorio
cargo build --release -p rid-cli       # herramienta de línea de comandos
cargo test -p rid-core                 # pruebas unitarias
```

El ejecutable se genera en `client/target/release/rid-app.exe`. Solicita privilegios de administrador mediante el manifiesto para que los desinstaladores los hereden.

## Estructura del proyecto

```
client/
  crates/rid-core/   análisis, reglas de restos, cuarentena, trazado ETW, desinstalación
  crates/rid-app/    interfaz nativa egui/eframe y manifiesto de recursos de Windows
  crates/rid-cli/    punto de entrada de línea de comandos
server/              servidor opcional de reglas y modelo de IA (Node.js)
```

## Servidor

Por defecto la aplicación se conecta al servicio público integrado. Defina `RARY_SERVER` al compilar para usar su propia instancia; el código está en `server/`.

## Privacidad

Sin cuentas, estadísticas ni telemetría. La clave de IA se guarda en el Administrador de Credenciales de Windows, nunca en archivos de configuración.

## Licencia

MIT — consulte [LICENSE](../LICENSE).
