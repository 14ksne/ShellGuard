# Architecture Technique : ShellGuard

---

## 1. Vue d'ensemble (Pipeline de Traitement)

l'architecture de ShellGuard repose sur le modèle de conception **Pipes lines
and Filters**. L'analyse s'effectue sous forme d'un pipeline séquentiel
allant de la lecture du fichier brut jusqu'a la génération des rapport finaux.

---

## 2. Les 5 Modules Principaux

### 2.1 Module d'Entrée et Découverte (Scanner)

- **Rôle :** Parcourir le répertoire de manière statique pour identifier les
fichiers entrant dans le périmètre d'analyse.
- **Cibles :** Les fichiers correspondant au motif `Dockerfile*`, les scripts
`.sh` et `.bash`, ainsi que les fichiers définis par un shebang `!#/bin/bash`.

### 2.2 Moteur d'Analyse Syntaxique (Parser ATS)

- **Rôle :** Transformer le texte brut des fichiers découvert en un Abre
Syntaxique Abstrait (ATS) compréhensible par la machine.
- **Technologie :** Utilisation de la crate `tree-sitter` avec les grammaires
natives pour Bash (`tree-sitter-bash`) et Dockerfile.

### 2.3 Moteur de Modélisation et Contexte (State Tracker)

- **Rôle :** Relier les informations isolées pour comprendre le build Docker
comme un ensemble interconnecté.
- **Actions :**
    - Lier les chemiens de fichiers de l'hôte (instruction `COPY`, `ADD`) aux
    commandes exécutées dans l'image (`RUN`, `CMD`, `ENTRYPOINT`).
    - Mémoriser et suivre, par étape de build les variables sensibles (`ARG`,
    `ENV`) et l'utilisateur courant (`USER`).
    - Effectuer une analyse de flux de donnés à l'interieur des scripts.

### 2.4 Moteur de Detection (Rules Engine)

- **Rôle :** Chercher les vulnérabilités en appliquant une logique métier sur
l'AST et le contexte généré précédemment.
- **Actions :**
    - Evaluation des 14 règles de sécurité documentées (catégories X, B et D).
    - Utilisation ciblée d'expression régulières (`regex`) pour trouver des
    tokens, des mots de passe ou des clés d'entropie.
    - Calcul et attribution d'un niveau de confiance (`HIGH`, `MEDIUM`, `LOW`)
    pour chaque constat, dégradé en cas d'incertitude.

### 2.5 Module d'Interface et Reporting (CLI & Exporter)

- **Rôle :** Restituer les résultats d'analyse à l'utilisateur ou au pipeline
CI/CD/
- **Technologie :**
    - Interface en ligne de commande (CLI) gérée via la crate `clap` (
    `shellguard scan .`).
    - Rapport formatés en Terminal `JSON` et `SARIF`
    - Implémentation de la politique d'échec (ex: code de retour `1` si gravité
    `high` et confience `medium`) pour bloquer les workflows Github Actions.

---

## 3. Arborescence du Code (Workspace Cargo)

L'implémentation en Rust suivra cette structure modulaire:

```txt
shellguard/
├── Cargo.toml
├── Cargo.lock
├── CONTRIBUTING.md
├── README.md
├── docs
|   ├── spec/
|       ├── ShellGuard_CdC.md
|       └── ShellGuard_Functional_Technical_Specification.md
├── src/
│   ├── main.rs       # Point d'entrée, orchestration du pipeline et CLI
│   ├── scanner/      # Découverte des fichiers (EF-01)
│   ├── ast/          # Parsing avec tree-sitter (EF-03)
│   ├── context/      # Modélisation et suivi d'état (EF-04, EF-05, EF-06)
│   ├── rules/        # Moteur de détection des 14 règles (EF-07)
│   ├── finding/      # Constats partagés entre règles et rapports (EF-07, EF-08)
│   └── report/       # Formats de sortie, confiance et politique CI (EF-08, EF-09, EF-10)
└── tests/            # Corpus de benchmark et tests de régression (EF-12)
```
