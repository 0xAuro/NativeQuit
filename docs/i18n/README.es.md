<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="Logo de NativeQuit" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  Plugin independiente para <a href="https://github.com/letilav0/VISE">VISE</a> que añade un botón <strong>Salir del juego</strong> al menú de pausa con Guardar y salir, 20 fondos de salida con vista previa en vivo, iconos de mando adaptativos y 13 idiomas. Todas las opciones se aplican al instante desde el menú de pausa.
</p>

---

<div align="center">

[![GitHub Downloads (all assets, all releases)](https://img.shields.io/github/downloads/0xAuro/NativeQuit/total?label=Total%20Downloads&style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases)
[![GitHub Downloads (specific asset, latest release)](https://img.shields.io/github/downloads/0xAuro/NativeQuit/latest/NativeQuit-v0.8.0.zip?displayAssetName=false&style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/tag/v0.8.0)
[![GitHub Release Date](https://img.shields.io/github/release-date/0xAuro/NativeQuit?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/latest)
[![GitHub Release Version](https://img.shields.io/github/v/release/0xAuro/NativeQuit?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/latest)

[![Mod size](https://img.shields.io/badge/Mod_Size-378.6_KiB-0891b2?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/releases/tag/v0.8.0)
![GitHub repo size](https://img.shields.io/github/repo-size/0xAuro/NativeQuit?style=for-the-badge)
[![GitHub Issues](https://img.shields.io/github/issues/0xAuro/NativeQuit?style=for-the-badge)](https://github.com/0xAuro/NativeQuit/issues)

[![GitHub License](https://img.shields.io/github/license/0xAuro/NativeQuit?label=License&style=for-the-badge&logo=gnu&logoColor=white)](https://github.com/0xAuro/NativeQuit/blob/main/LICENSE)
[![Rust 1.100.1](https://img.shields.io/badge/Rust-1.100.1-orange?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/0xAuro/NativeQuit/blob/main/rust-toolchain.toml)
[![VISE plugin](https://img.shields.io/static/v1?label=VISE&message=plugin&labelColor=555555&color=8B5CF6&style=for-the-badge)](https://github.com/letilav0/VISE)

</div>

<p align="center">
  <a href="../../README.md">English</a> | <a href="README.fr.md">Français</a> | <a href="README.de.md">Deutsch</a> | <a href="README.it.md">Italiano</a> | <strong>Español</strong> | <a href="README.pt.md">Português</a> | <a href="README.pl.md">Polski</a><br>
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## Instalación

Requiere Windows 10 u 11 x64 y [VISE](https://github.com/letilav0/VISE) `v1.2.2+` recomendado, o `v1.1.0+` mínimo con ABI 1.10 o superior.

1. Descarga `NativeQuit-vX.Y.Z.zip` desde [Releases](https://github.com/0xAuro/NativeQuit/releases).
2. Extrae `NativeQuit.asi` y `NativeQuit.ini` en tu carpeta `plugins/`.
3. Inicia el juego y selecciona **Salir del juego** en el menú de pausa, o abre Menú de pausa, VISE Plugins, Native Quit para personalizar los fondos y opciones en vivo.

## Características

### Guardar y salir

Al seleccionar **Salir del juego** se abre el aviso de salida a pantalla completa del juego con **Guardar y salir**, **Salir sin guardar** y **Cancelar**.

- **Guardado automático verificado.** **Guardar y salir** lanza un guardado automático y espera a que VISE confirme que terminó de escribir antes de cerrar. Si el guardado está bloqueado durante una misión, el juego permanece abierto y te avisa.
- **Confirmación sin guardar.** **Salir sin guardar** atenúa la pantalla de salida tras una rápida confirmación de **SÍ** o **NO**. También puedes desactivar **Guardar antes de salir** para usar el aviso clásico, o activar **Omitir confirmación** para cerrar de inmediato.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/pause-menu-entry.png" alt="Entrada Salir del juego dentro del menú de pausa" width="100%"><br>
      <sub><b>Entrada en el menú de pausa.</b> Añade Salir del juego directamente al menú de pausa, o dentro de VISE Plugins en versiones antiguas de VISE.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/confirm-modal.jpg" alt="Pantalla completa Salir del juego con los botones Guardar y salir, Salir sin guardar y Cancelar" width="100%"><br>
      <sub><b>Guardar y salir a pantalla completa.</b> Guarda antes de cerrar, sale sin guardar o cancela desde la pantalla de aviso del juego.</sub>
    </td>
  </tr>
</table>
</div>

<p align="center">
  <img src="../../assets/quit-without-saving-confirm.jpg" alt="Aviso de salida atenuado con barra inferior de confirmación Salir sin guardar" width="100%"><br>
  <sub><b>Confirmación al salir sin guardar.</b> Elegir Salir sin guardar atenúa el aviso tras una segunda comprobación con indicadores en vivo de mando o teclado.</sub>
</p>

> [!IMPORTANT]
> Guardar y salir espera a que VISE confirme la escritura del guardado automático antes de cerrar el juego. En versiones de VISE no compatibles sin seguimiento de escritura de guardado, Guardar y salir cancela el cierre en lugar de arriesgar progreso sin guardar.

---

### Fondos de salida y vista previa en vivo

NativeQuit rota entre 20 fondos del juego sin repetir ninguno hasta completar la lista activa, o fija un único fondo estático. Al pasar el cursor sobre cualquier fondo en los ajustes se muestra una vista previa en vivo decodificada desde tus archivos locales del juego; este repositorio no incluye texturas del juego.

1. Valla de púas (Rosa)
2. Palmeras (Rosa)
3. Tacones y billetes (Rosa)
4. Piscina y flamenco (Azul)
5. Tacones y martini (Azul)
6. Flamencos (Azul)
7. Yate de lujo
8. Superdeportivo
9. Horizonte urbano
10. Sombrillas de playa
11. Playa desde arriba
12. Hidroavión
13. Hotel Art Déco
14. Martini y gafas
15. Pistola y balas
16. Juncos de marisma
17. Palmeras (Morado)
18. Palmar (Morado)
19. Hojas de palmera
20. Escalera de piscina (Azul)

---

### Entrada, idiomas y cierre

- **Cualquier dispositivo.** Funciona a la vez con Xbox, PlayStation, Nintendo Switch, teclado y ratón, con los iconos de botones correspondientes.
- **Cierre limpio.** Cierra el juego como Alt+F4 sin dejar procesos colgados en segundo plano, funciona con superposiciones de Frame Generation y recurre a un panel dibujado si los avisos a pantalla completa están desactivados o no disponibles.
- **13 idiomas.** Sigue automáticamente el idioma del juego o permite elegir uno manualmente: inglés, francés, alemán, italiano, español, portugués, polaco, ruso, coreano, japonés, chino simplificado, chino tradicional y turco.
- **Avisos de actualización.** Notificaciones opcionales al iniciar cuando sale una versión más reciente de NativeQuit o VISE.

## Ajustes en el juego

Todas las opciones están organizadas en 3 pestañas del menú de pausa en Menú de pausa, VISE Plugins, Native Quit en VISE `v1.2.2+`. Los cambios se aplican al instante y se guardan en `NativeQuit.ini`.

| Pestaña | Opciones |
| :--- | :--- |
| Salida y aviso | Guardar antes de salir, Omitir confirmación, Aviso nativo a pantalla completa, Fondo del aviso aleatorio, Fondo del aviso |
| Fondos | Activa o excluye cada uno de los 20 fondos con nombre de la rotación aleatoria con tarjeta de vista previa en vivo al pasar el cursor |
| Opciones | Idioma, Buscar actualizaciones, Avisar si VISE está desactualizado |

> [!NOTE]
> Los cambios manuales en `NativeQuit.ini` también se recargan en caliente mientras el juego se ejecuta. Todas las claves figuran en [NativeQuit.ini.example](../../NativeQuit.ini.example). Los registros se guardan en `NativeQuit.log` junto al plugin.

## Versiones

Consulta [CHANGELOG.md](../../CHANGELOG.md) para ver el historial completo de versiones.

## Compilar desde el código fuente ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Requiere [Rust](https://www.rust-lang.org/) mediante [`rust-toolchain.toml`](../../rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeQuit.git
cd NativeQuit
cargo build --release --locked
```

Renombra `target\release\NativeQuit.dll` a `NativeQuit.asi`, copia `NativeQuit.ini.example` a `NativeQuit.ini` y coloca ambos archivos en `plugins/`.

## Créditos

NativeQuit se apoya en estos proyectos de código abierto:

- Desarrollo de NativeQuit, interfaz del menú de pausa y localización por [@0xAuro](https://github.com/0xAuro).
- [VISE](https://github.com/letilav0/VISE) (MIT) para el cargador de plugins host y la API de páginas GameUI (ver [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs) por Ahmet Dedeler (MIT OR Apache-2.0) para el detiling Gfx10 en tiempo de ejecución y decodificación de vistas previas de texturas BC7/BC1 (ver [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), adaptado a través de [@thyaguster](https://github.com/thyaguster) (MIT), para iconos de mando y teclado.

## Licencia

GPL-3.0-or-later. Sin afiliación con el titular de los derechos del juego. Este repositorio no incluye archivos del juego, recursos, partidas guardadas ni binarios de SDK propietarios. Ver [LICENSE](../../LICENSE).
