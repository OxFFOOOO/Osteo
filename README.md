# Osteo

Application de gestion de patientèle pour ostéopathes, vibecodée en Rust.
Elle tourne en local sur l'ordinateur, sans serveur ni navigateur.

> **Projet en cours de développement et de test.** Il n'existe pas encore de
> version stable : ne l'utilisez pas avec de vraies données de patients.

![Une consultation dans Osteo (patient et données fictifs)](docs/capture-consultation.png)

## Fonctionnalités

**Patients**
- Dossier patient complet : état civil, coordonnées, mode de vie, antécédents, note importante.
- Recherche instantanée en pleine page par nom, prénom, nom de naissance, date de naissance ou téléphone (sans tenir compte des accents ni de la casse), au clavier (↑ ↓, Entrée) et accessible de partout avec Ctrl K.
- Documents joints (PDF, JPEG, PNG) stockés dans la base, donc inclus dans les sauvegardes.
- Suppression conforme au RGPD : tout ce qu'aucune facture ne référence est effacé, le reste est anonymisé.

**Consultations**
- Saisie libre par rubriques, avec enregistrement automatique.
- Clôture de la séance avec décision de facturation (facturée ou non facturée, avec motif).
- Modèles de consultation propres à chaque praticien : un motif reconnu (« lumbago », « torticolis »…) propose une trame qui remplit les rubriques vides, et une liste de drapeaux rouges à écarter, avec la conduite à tenir et une ligne à consigner dans l'anamnèse. Quatorze exemples fournis, à relire avant usage : lombalgie, cervicalgie, dorsalgie / costalgie, épaule, hanche / fesse, genou, cheville / pied, coude / poignet / main, bilan / check-up, céphalées, ATM / mâchoire, femme enceinte, post-partum et nourrisson. Un modèle peut aussi être proposé d'office selon l'âge du patient (le modèle Nourrisson l'est avant 2 ans).
- Drapeaux rouges et psychosociaux (orange, jaune, bleu, noir) à côté de la consultation, et questionnaires validés recommandés selon le motif et les drapeaux cochés.

**Tests cliniques**
- Carte à côté de la consultation : régions en un clic (lombaire, sacro-iliaque, cervical, épaule, hanche, genou, cheville / pied, vertiges, neurologique des membres inférieur et supérieur, signes centraux), tests rangés par structure, boutons `D − +` et `G − +` sur chaque ligne, sensibilité et spécificité affichées quand elles sont connues.
- Examen neurologique par racine (L2–S1, C5–T1) : réflexe, force cotée de 5 à 0 et sensibilité du dermatome, de chaque côté.
- Conclusions mises à jour à chaque résultat : probabilité après tests (a priori × rapports de vraisemblance, toujours « indicatif »), règles de groupe (Laslett, Wainner, Park, Sutlive, Ottawa cheville et genou).
- Bloc « Tests cliniques » tenu à jour dans l'examen clinique (un test par ligne, par zone), sans jamais écraser ce que le praticien a écrit.
- Fiche de chaque test (comment le faire, critère de positivité, Se / Sp / LR, effet du résultat), saisie au clavier dans l'examen (`/slump +d!`, `/laslett +-+.`), onglet Hypothèses (pistes repérées dans l'anamnèse, tests pour écarter ou confirmer, test suivant le plus utile), rappel du résultat de la séance précédente, régions cochées d'office par les modèles.
- Les valeurs du catalogue ont été saisies de mémoire et restent à vérifier contre leurs sources.

**Facturation** (règles françaises)
- Numérotation `AAAA-NNNN` continue, par praticien.
- Factures immuables une fois émises, corrections par avoir.
- PDF générés avec [Typst](https://typst.app), avec tampon et signature.
- Envoi des factures par e-mail (SMTP ; le mot de passe reste dans le trousseau du système).
- Liste filtrable par période, suivi des encaissements, exports CSV (dont un export anonymisé).

**Cabinet**
- Plusieurs praticiens (mot de passe Argon2) et plusieurs cabinets, avec un SIRET par lieu d'exercice.
- Connexion sans saisie, en option, sur son propre ordinateur : le mot de passe est gardé dans le trousseau du système et Osteo s'ouvre avec la session.
- Rôle administrateur, mise en retrait d'un praticien, archivage d'un cabinet.
- Tarifs propres à chaque praticien.
- Tableau de bord : activité, chiffre d'affaires, encaissements, comparaison avec une période passée.

**Données**
- Base SQLite locale, en un seul fichier.
- Sauvegardes automatiques avec rotation, export et restauration manuels.
- Import d'une base LibreOsteo existante (patients, consultations, factures, documents).

**Interface**
- Thèmes : Clair et Sombre, Catppuccin Latte et Mocha, Dracula, Everforest, Gruvbox clair et sombre, Kanagawa, Nord, Rosé Pine Dawn et Moon, Tokyo Night (contrastes WCAG AA vérifiés par les tests).
- Couleur d'accent au choix dans chaque thème (violet, lavande, vert, sarcelle, rose… selon la palette, jamais une couleur de drapeau), dans « Mon profil › Préférences ».
- Animations discrètes (menu, changement de thème en fondu, notifications, drapeaux, recherche, fenêtres), désactivables dans « Mon profil » (Animations : aucune).
- Mise en page adaptée à la taille de la fenêtre.
- Navigation complète au clavier (Tab / Maj+Tab).

## Installation

Des archives prêtes à l'emploi (Linux, Windows, macOS) sont publiées sur la page [Releases](https://github.com/OxFFOOOO/Osteo/releases) du dépôt. Sinon, on peut compiler le programme.

### Prérequis

- [Rust](https://www.rust-lang.org/tools/install) (édition 2024, donc Rust 1.85 ou plus récent).
- Sous Linux : les bibliothèques graphiques habituelles (Wayland ou X11, Vulkan ou OpenGL),
  et `xdg-desktop-portal` pour les fenêtres de choix de fichier.

SQLite est compilé avec le programme : aucune bibliothèque système n'est nécessaire.

### Compiler et lancer

```sh
git clone https://github.com/OxFFOOOO/Osteo.git
cd Osteo
cargo run --release
```

### Sous NixOS

Le fichier `shell.nix` fournit la chaîne de compilation et rend visibles les
bibliothèques graphiques chargées au démarrage :

```sh
nix-shell
cargo run
```

Avec [direnv](https://direnv.net), l'environnement se charge tout seul après un `direnv allow`.

## Utilisation

Au premier lancement, Osteo demande de créer le premier praticien (qui devient
administrateur) et le premier cabinet.

| Donnée | Emplacement par défaut |
| --- | --- |
| Base de données | `~/.local/share/osteo/osteo.db` |
| Sauvegardes | à côté de la base |
| Factures PDF | `~/Documents/Osteo/Factures/<année>/` |

Pour essayer le programme sans toucher à vos données, utilisez une base temporaire :

```sh
OSTEO_DB=/tmp/essai.db cargo run
```

> La base n'est pas chiffrée : les mots de passe protègent l'accès à l'interface,
> pas le fichier. Protégez votre session et vos sauvegardes.

## Développement

```sh
cargo test       # tests unitaires et tests de comportement de l'interface
cargo clippy
cargo fmt
```

Aperçu du modèle de facture :

```sh
OSTEO_PDF=/tmp/facture.pdf cargo test apercu_facture -- --ignored
```

### Organisation du code

| Dossier | Rôle |
| --- | --- |
| `src/app.rs` | État de l'application et boucle de messages ([Iced](https://iced.rs), architecture Elm) |
| `src/ui/` | Un fichier par écran ou composant |
| `src/model/` | Types métier, sans dépendance à l'interface |
| `src/db/` | Accès SQLite et migrations |
| `src/invoicing/`, `src/pdf.rs`, `src/mail/` | Facturation, PDF, envoi des e-mails |
| `src/import/` | Import depuis LibreOsteo |
| `assets/` | Modèle de facture Typst, polices Inter, icônes Lucide |

## Crédits

- Police [Inter](https://rsms.me/inter/) (SIL Open Font License 1.1).
- Icônes [Lucide](https://lucide.dev) (licence ISC).
