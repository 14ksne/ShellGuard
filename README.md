# ShellGuard

**ShellGuard** est un analyseur statique de sécurité conçu pour détecter les
risques et les vulnérabilités à l'intersection des `Dockerfiles` et des scripts
Shell associés, sans jamais avoir à les exécuter.

---

## Contexte et Objectifs

Lors de la construction d'images Docker, les outils d'analyse statique
habituels (comme ShellCheck ou Hadolint) examinent les fichiers
individuellement. ShellGuard innove en analysant le processus de *build* dans
son ensemble.

L'objectif est d'indentifier les risques de sécurité qui émergent de
l'interaction entre les instructions Docker (comme `COPY`, `RUN`, `USER`, `ENV`)
et l'éxecution des scripts Shell dans l'image.

### Ce que fais ShellGuard :

- **Découverte automatique** des `Dockerfiles` et scripts Shell (`.sh`, `.bash`,
shebangs) dans un projet.
- **Analyse statique sécurisé :** aucun script n'est éxecuté. L'analyse repose
sur le parsing de l'AST via `Tree-sitter`.
- **Moteur de détection avancé :** implémente 14 règles de sécurité ciblant
l'exposition de secrets, l'élévation de privillège ou l'exécution de commandes
dangereuse.
- **Suivi de contexte :** relie les chemins `COPY`/`ADD` à leur utilisation
(`USER`) et des variables sensibles (`ARG`, `ENV`) par étape de build.
- **Rapport multi-formats :** génère des rapports clairs pour le terminal, ou
structurés en JSON ou SARIF.

---

## Installation

1. Assurez-vous d'avoir [Rust et Cargo](https://rustup.rs/) installé sur votre
système.
2. Clonez le dépôt et compilez le projet :

```bash
git clone https://github.com/1aksne/ShellGuard.git
cd ShellGuard
cargo build --release
```

Le binaire exécutable statique sera généré dans `target/release/shellguard`.

---

## Utilisation

### En local (Mode développeur)

Pour lancer une analyse sur un répertoire contenant vos fichiers Docker et
scripts:

```bash
shellguard scan .
```

Cette commande affiche les alertes de sécurité dans votre terminal avec leur
niveau de confiance (HIGH, MEDIUM, LOW) et la ligne concernée.

### En intégration Continue (Mode DevOps)

ShellGuard est pensé s'intégrer nativement dans vos pipelines CI/CD en tant
qu'étape bloquante.

Il configurera un code de sortie d'erreur (`1`) si une vulnérabilité est
détecté selon votre politique 

---

## Développement

La version de Rust (1.95.0, édition 2024) est épinglée dans
`rust-toolchain.toml` : `rustup` l'installe automatiquement à la première
commande `cargo`.

### Compiler

```bash
cargo build            # build de développement
cargo build --release  # build optimisé -> target/release/shellguard
```

### Tester

```bash
cargo test             # tests unitaires (src/) et d'intégration (tests/)
```

### Vérifications exécutées par la CI

Ces commandes doivent passer avant d'ouvrir une Pull Request :

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

### Structure du projet

```txt
src/
├── main.rs      # CLI (`shellguard scan`)
├── lib.rs       # Point d'entrée de la bibliothèque
├── scanner/     # Découverte des fichiers (EF-01)
├── ast/         # Parsing Tree-sitter (EF-03)
├── context/     # Modélisation et suivi d'état (EF-04 à EF-06)
├── rules/       # Règles de détection (EF-07)
├── finding/     # Constats partagés entre règles et rapports
└── report/      # Confiance, rapports et politique CI (EF-08 à EF-10)
tests/           # Tests d'intégration
docs/specs/      # Cahier des charges et spécification technique
```

---

## Contribution

Nous suivons le cycle de développement documenté dans notre cahier des charges.
N'hésitez pas à consulté notre fichier `CONTRIBUTING.md` pour connaître notre
workflow basé sur les branches et les Pull Requests.
