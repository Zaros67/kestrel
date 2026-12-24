# Kestrel

**Touch panel made for the ASUS ROG Strix XG129C (1920 × 720).** A light, open alternative to ASUS Control Panel. The interface is in French.

**Panneau tactile fait pour l'écran ASUS ROG Strix XG129C.** Une alternative libre et légère à ASUS Control Panel.

![Kestrel](docs/kestrel.png)

> Projet perso, partagé tel quel, sans support : si ça te sert, tant mieux.
> Personal project, shared as is, no support. Not affiliated with ASUS, Discord, NVIDIA or Home Assistant.

## Ce que ça fait
- **Discord** : micro, casque, salon en cours, volume de chaque personne
- **Mixeur Windows** : volume par appli, sortie audio, niveaux en direct
- **Lecture en cours** : titre, pochette, commandes
- **Tuiles** : applis, sites, raccourcis clavier, captures (Windows ou ShareX), clip NVIDIA
- **Températures**, charges et ventilateurs ; modes Silencieux, Performances et Turbo sur PC portable ASUS
- **Graphiques** des 5 dernières minutes, en glissant sur la barre du haut : températures (SSD compris), utilisation, watts, fréquences, ventilateurs, mémoire
- **Lumières** Home Assistant : luminosité, couleurs, ambiances
- Couleurs reprises d'Armoury Crate, écran de veille, et le jeu garde le clavier quand tu touches le panneau

Rust et WebView2, un seul exe, aucune télémétrie.

## Installer
Il faut Windows 10 ou 11 et [Rust](https://rustup.rs) (avec les outils C++ de Visual Studio).

1. Télécharge le code, puis lance `compiler.bat`.
2. Ouvre `Kestrel\kestrel.exe`. Il trouve le XG129C tout seul ; un autre écran se choisit dans les réglages, sans garantie.

Réglages : `Kestrel\config.json`. Journal : `Kestrel\kestrel.log`. Ne partage pas ce dossier : il contient tes liaisons (jetons chiffrés par Windows) et tes réglages.

## Relier Discord
Discord réserve ce type d'accès aux applis qu'il a validées, ou à leur propriétaire. Il faut donc créer la tienne :

1. https://discord.com/developers/applications, « New Application »
2. Page OAuth2 : ajoute la redirection `http://localhost`, active « Public Client », enregistre
3. Dans Kestrel, Réglages : colle le Client ID, « Relier », puis accepte dans Discord

Un seul logiciel à la fois peut piloter le micro et le casque : ferme les autres (Stream Deck, G Hub…).

## Relier Home Assistant (facultatif)
Ajoute la tuile « Lumières », touche-la et suis les étapes. Seules les adresses locales en `http://` marchent.

Au départ, Kestrel prend tes 12 premières lumières et 9 premières ambiances. Pour choisir, quitte Kestrel et remplis `home` dans `config.json` :

```json
"home": {
  "url": "http://192.168.1.10:8123",
  "lights": [
    { "id": "light.salon", "name": "Salon", "icon": "bulb" },
    { "id": "light.lampadaire", "name": "Lampadaire", "icon": "lamp", "switch": "switch.lampadaire" }
  ],
  "scenes": [ { "id": "scene.film", "name": "Film", "icon": "film" } ]
}
```

- `icon` : `bulb`, `lamp`, `desk`, `pad`, `wave`, `sofa`, `film`, `moon`
- `switch` (rare) : pour une lampe à deux zones dont la lumière commande en fait tout l'appareil ; mets ici l'interrupteur de la zone

## À savoir
- **Modes ROG** : changer de mode écrit dans le firmware ASUS, par le même pilote qu'Armoury Crate (`ATKACPI`). Essayé sur **un seul** PC portable ROG. Les boutons n'apparaissent que si le pilote répond ; à tes risques.
- **EncoreTube** : liaison facultative avec [mon lecteur YouTube Music](https://github.com/Zaros67/encoretube). Sans lui, rien ne s'affiche.

## Licence
Code sous [GPL-3.0](LICENSE) ou ultérieure. Le faucon (logo dans `ui/index.html`, icônes dans `assets/`) n'est pas couvert par cette licence : il reste à son auteur, mets le tien si tu publies une version modifiée.
Polices Inter, Tektur et JetBrains Mono sous [SIL OFL 1.1](ui/fonts).
