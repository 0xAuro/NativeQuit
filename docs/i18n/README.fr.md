<p align="center">
  <img src="https://raw.githubusercontent.com/0xAuro/NativeQuit/refs/heads/main/assets/icon.png" alt="Logo NativeQuit" width="100">
</p>

<h1 align="center">NativeQuit</h1>

<p align="center">
  Plugin <a href="https://github.com/letilav0/VISE">VISE</a> autonome qui ajoute un bouton <strong>Quitter le jeu</strong> au menu Pause avec Sauvegarder et quitter, 20 arrière-plans de sortie avec aperçu en direct, des icônes de manette adaptatives et 13 langues. Chaque option s'applique en direct depuis le menu Pause.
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
  <a href="../../README.md">English</a> | <strong>Français</strong> | <a href="README.de.md">Deutsch</a> | <a href="README.it.md">Italiano</a> | <a href="README.es.md">Español</a> | <a href="README.pt.md">Português</a> | <a href="README.pl.md">Polski</a><br>
  <a href="README.ru.md">Русский</a> | <a href="README.ko.md">한국어</a> | <a href="README.ja.md">日本語</a> | <a href="README.zh.md">简体中文</a> | <a href="README.zh-tw.md">繁體中文</a> | <a href="README.tr.md">Türkçe</a>
</p>

## Installation

Nécessite Windows 10 ou 11 x64 et [VISE](https://github.com/letilav0/VISE) `v1.2.2+` recommandé, ou `v1.1.0+` minimum avec l'ABI 1.10 ou plus récente.

1. Téléchargez `NativeQuit-vX.Y.Z.zip` depuis [Releases](https://github.com/0xAuro/NativeQuit/releases).
2. Extrayez `NativeQuit.asi` et `NativeQuit.ini` dans votre dossier `plugins/`.
3. Lancez le jeu et sélectionnez **Quitter le jeu** dans le menu Pause, ou ouvrez Menu Pause, VISE Plugins, Native Quit pour personnaliser les arrière-plans et les options en direct.

## Fonctionnalités

### Sauvegarder et quitter

Sélectionner **Quitter le jeu** ouvre l'écran de sortie plein écran du jeu avec **Sauvegarder et quitter**, **Quitter sans sauvegarder** et **Annuler**.

- **Sauvegarde automatique vérifiée.** **Sauvegarder et quitter** déclenche une sauvegarde automatique et attend que VISE confirme la fin de l'écriture avant de fermer. Si la sauvegarde est bloquée pendant une mission, le jeu reste ouvert et vous en informe.
- **Confirmation sans sauvegarde.** **Quitter sans sauvegarder** assombrit l'écran de sortie derrière une rapide confirmation **OUI** ou **NON**. Vous pouvez aussi désactiver **Sauvegarder avant de quitter** pour retrouver l'invite classique, ou activer **Ignorer la confirmation** pour fermer immédiatement.

<div align="center">
<table>
  <tr>
    <td align="center" width="50%">
      <img src="../../assets/pause-menu-entry.png" alt="Entrée Quitter le jeu dans le menu Pause du jeu" width="100%"><br>
      <sub><b>Entrée du menu Pause.</b> Ajoute Quitter le jeu directement au menu Pause, ou dans VISE Plugins sur les versions plus anciennes de VISE.</sub>
    </td>
    <td align="center" width="50%">
      <img src="../../assets/confirm-modal.jpg" alt="Écran plein écran Quitter le jeu avec les boutons Sauvegarder et quitter, Quitter sans sauvegarder et Annuler" width="100%"><br>
      <sub><b>Sauvegarder et quitter en plein écran.</b> Sauvegarde avant de fermer, quitte sans sauvegarder ou annule depuis l'écran d'alerte du jeu.</sub>
    </td>
  </tr>
</table>
</div>

<p align="center">
  <img src="../../assets/quit-without-saving-confirm.jpg" alt="Alerte de sortie assombrie avec barre de confirmation Quitter sans sauvegarder en bas" width="100%"><br>
  <sub><b>Confirmation de sortie sans sauvegarde.</b> Choisir Quitter sans sauvegarder assombrit l'alerte derrière une seconde vérification avec des invites manette ou clavier en direct.</sub>
</p>

> [!IMPORTANT]
> Sauvegarder et quitter attend que VISE confirme l'écriture de la sauvegarde automatique avant de fermer le jeu. Sur les versions de VISE non prises en charge sans suivi d'écriture de sauvegarde, Sauvegarder et quitter refuse de fermer afin d'éviter toute perte de progression.

---

### Arrière-plans de sortie et aperçu en direct

NativeQuit alterne parmi 20 arrière-plans du jeu sans répétition jusqu'à épuisement de la sélection active, ou fixe une image unique. Survoler un arrière-plan dans les paramètres affiche un aperçu en direct décodé depuis vos fichiers locaux du jeu ; ce dépôt ne contient aucune texture du jeu.

1. Clôture barbelée (Rose)
2. Palmiers (Rose)
3. Talons et billets (Rose)
4. Piscine et bouée flamant (Bleu)
5. Talons et martini (Bleu)
6. Flamants roses (Bleu)
7. Yacht de luxe
8. Voiture de sport
9. Horizon urbain
10. Parasols de plage
11. Plage vue du ciel
12. Hydravion
13. Hôtel Art déco
14. Martini et lunettes
15. Pistolet et balles
16. Herbes des marais
17. Palmiers (Violet)
18. Palmeraie (Violet)
19. Feuilles de palmier
20. Échelle de piscine (Bleu)

---

### Contrôles, langues et fermeture

- **Tous les périphériques.** Fonctionne simultanément avec les manettes Xbox, PlayStation, Nintendo Switch, le clavier et la souris, avec des icônes de boutons adaptées.
- **Fermeture propre.** Ferme le jeu comme Alt+F4 sans laisser de processus bloqué en arrière-plan, fonctionne avec les overlays de Frame Generation et bascule vers un panneau dessiné si les alertes plein écran sont désactivées ou indisponibles.
- **13 langues.** S'adapte automatiquement à la langue du jeu, ou se choisit manuellement : anglais, français, allemand, italien, espagnol, portugais, polonais, russe, coréen, japonais, chinois simplifié, chinois traditionnel et turc.
- **Alertes de mise à jour.** Notifications facultatives au démarrage lorsqu'une nouvelle version de NativeQuit ou de VISE est disponible.

## Paramètres en jeu

Toutes les options sont regroupées dans 3 onglets du menu Pause sous Menu Pause, VISE Plugins, Native Quit sur VISE `v1.2.2+`. Les changements prennent effet immédiatement et sont enregistrés dans `NativeQuit.ini`.

| Onglet | Options |
| :--- | :--- |
| Quitter et alerte | Sauvegarder avant de quitter, Ignorer la confirmation, Alerte plein écran native, Arrière-plan aléatoire, Arrière-plan de l'alerte |
| Arrière-plans | Active ou exclut chacun des 20 arrière-plans nommés de la rotation aléatoire avec une carte d'aperçu en direct au survol |
| Options | Langue, Rechercher les mises à jour, Avertir si VISE est obsolète |

> [!NOTE]
> Les modifications manuelles dans `NativeQuit.ini` sont aussi rechargées à chaud pendant que le jeu tourne. Toutes les clés sont répertoriées dans [NativeQuit.ini.example](../../NativeQuit.ini.example). Les journaux sont écrits dans `NativeQuit.log` à côté du plugin.

## Versions

Consultez [CHANGELOG.md](../../CHANGELOG.md) pour l'historique complet des versions.

## Compiler depuis les sources ![Static Badge](https://img.shields.io/badge/Devs-o?color=purple)

Nécessite [Rust](https://www.rust-lang.org/) via [`rust-toolchain.toml`](../../rust-toolchain.toml).

```powershell
git clone https://github.com/0xAuro/NativeQuit.git
cd NativeQuit
cargo build --release --locked
```

Renommez `target\release\NativeQuit.dll` en `NativeQuit.asi`, copiez `NativeQuit.ini.example` vers `NativeQuit.ini`, puis placez les deux fichiers dans `plugins/`.

## Crédits

NativeQuit repose sur les projets open source suivants :

- Développement de NativeQuit, interface du menu Pause et traductions par [@0xAuro](https://github.com/0xAuro).
- [VISE](https://github.com/letilav0/VISE) (MIT) pour le chargeur de plugins hôte et l'API de pages GameUI (voir [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [bcpack-rs](https://github.com/Ahmet-Dedeler/bcpack-rs) par Ahmet Dedeler (MIT OR Apache-2.0) pour le detiling Gfx10 à l'exécution et le décodage d'aperçus de textures BC7/BC1 (voir [THIRD-PARTY.txt](../../THIRD-PARTY.txt)).
- [Kenney Input Prompts](https://kenney.nl/assets/input-prompts) (CC0 1.0 Public Domain), adapté via [@thyaguster](https://github.com/thyaguster) (MIT), pour les icônes de manette et de clavier.

## Licence

GPL-3.0-or-later. Non affilié au détenteur des droits du jeu. Ce dépôt ne fournit aucun fichier, ressource, sauvegarde ni binaire de SDK propriétaire du jeu. Voir [LICENSE](../../LICENSE).
