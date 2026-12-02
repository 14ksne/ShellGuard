# Décisions techniques proposées

**Statut : Proposé (à valider par relecture de la PR)**
**Date : 2 décembre 2026**

Ce document regroupe quatre décisions à valider avant la suite du développement. Ce sont des propositions, pas des décisions finales. Chaque point distingue ce qui est déjà fixé (cahier des charges ou dépôt) de ce qui est proposé.

---

## 1. Versions de Rust, de l'édition, de Tree-sitter et des grammaires

### Déjà fixé dans le dépôt

- Compilateur : `1.95.0` (`rust-toolchain.toml`, et `dtolnay/rust-toolchain@1.95.0` dans la CI). `rust-version = "1.95"` dans `Cargo.toml`.
- Édition : `2024`.
- Dépendances épinglées avec `=` et `Cargo.lock` versionné. La CI utilise `--locked`.
  - `clap 4.6.7`, `regex 1.13.1`, `serde 1.0.229`, `serde_json 1.0.154`
  - `tree-sitter 0.27.2`, `tree-sitter-bash 0.25.1`, `tree-sitter-containerfile 0.9.2`
- Les deux grammaires partagent `tree-sitter-language 0.1.9` (voir `Cargo.lock`) et se chargent avec `LANGUAGE.into()` (`src/ast/mod.rs`).
- Grammaire Dockerfile : `tree-sitter-containerfile` (licence MIT, mainteneur WharfLab, dérivée de `camdencheek/tree-sitter-dockerfile`, dont la notice MIT est conservée).

### Proposition

- Conserver ces versions. Une mise à jour du compilateur ou de tree-sitter se fait dans une PR séparée, jamais en même temps qu'une fonctionnalité.
- Aligner le cahier des charges (§4.1 : « édition 2021/2024 ») sur `2024`.
- Spike semaine 1 : mesurer le nombre de nœuds `ERROR` de `tree-sitter-containerfile` sur 100 Dockerfiles réels, heredocs compris. Les tests actuels (`tests/parsing.rs`) ne couvrent que des entrées simples.
- Solution de repli si le résultat est mauvais : parseur Dockerfile écrit à la main, Tree-sitter pour Bash uniquement.

### Non vérifié

- Le comportement de la grammaire sur les heredocs et sur des Dockerfiles réels (objet du spike).

---

## 2. Sévérité par règle et politique CI

### Fixé par le cahier des charges (EF-10)

- Code de sortie `1` si au moins une détection `HIGH` a une confiance supérieure ou égale à `MEDIUM`, sinon `0`.
- Valeurs par défaut : `fail_on = high`, `min_confidence = medium`.
- Pas de code de sortie `2`.

### Proposition : sévérité (le cahier ne la fixe pas)

- `HIGH` : X-001, X-002, X-003, X-004, X-005, B-001, B-002, B-005, B-006.
- `MEDIUM` : X-006, B-003, B-004, D-001, D-002.

### Proposition : confiance

- Correspondance littérale ou format connu : `HIGH`.
- Heuristique seule (nom de secret, entropie) : `MEDIUM`.
- `source` et `trap` : `LOW`. Ajouter `${!x}` à cette liste.
- Toute autre limite baisse la confiance d'un niveau, avec `LOW` comme plancher.

### À trancher

- Si l'outil échoue lui-même (chemin illisible), le cahier ne dit rien. Retourner `0` laisserait passer un pipeline sans analyse. Proposition : code `1` avec un message d'erreur clair, noté comme exception volontaire dans le rapport final.

---

## 3. Fichiers ambigus, liens symboliques, syntaxes non prises en charge

### Fixé par le cahier des charges

- Dockerfiles : `Dockerfile*` uniquement.
- Scripts : `.sh` et `.bash` (par l'extension), fichiers Bash identifiés par `#!/bin/bash`, et fichiers ciblés par `COPY`/`ADD`.
- zsh et PowerShell sont exclus.
- Jokers dans `COPY`, `COPY --from`, `ADD` depuis une URL et heredocs : lacunes connues, jamais présentées comme prises en charge.

### Proposition

- `.sh` et `.bash` : toujours analysés avec le parseur Bash. Un shebang zsh ou PowerShell déclenche une limite SYNTAXE.
- Sans extension : analysés seulement avec `#!/bin/bash` ou `#!/usr/bin/env bash`. Les autres interpréteurs sont ignorés et comptés dans le résumé (« interpréteur non pris en charge »).
- Sans extension ni shebang : ignorés, sauf si un `COPY` et un `RUN` les utilisent. Analyse alors en Bash avec une `AnalysisLimit`.
- Fichiers binaires ou non UTF-8 : ignorés avec un avertissement.
- Liens symboliques : non suivis, limite CHEMIN enregistrée, aucune lecture hors de la racine. Une source `COPY` hors du contexte de build est aussi une limite CHEMIN.
- Nœuds `ERROR` : fichier marqué `partial`, règles exécutées sur les parties valides, limite SYNTAXE enregistrée, confiance abaissée. Le résumé indique « N analysés, M partiels ».

---

## 4. Corpus de benchmark : sources et conditions d'utilisation

Liste de vérification issue des pages officielles. Ce n'est pas un avis juridique.

### GitHub (conditions en vigueur depuis le 27 avril 2026)

- Les dépôts publics peuvent être consultés et « forkés ». Toute autre réutilisation dépend de la licence du dépôt (§D.5). Les conditions ne restreignent pas elles-mêmes l'usage licite du contenu public (§D.8).
- Politique d'utilisation acceptable §7 : les chercheurs peuvent utiliser des données publiques non personnelles, mais seulement si les publications qui en résultent sont en libre accès. L'usage de l'API n'est pas du scraping.
- Conditions §H : les requêtes API abusives peuvent entraîner une suspension. Il est interdit de partager des jetons pour dépasser les limites.

### Proposition

- Utiliser l'API avec un seul jeton.
- Garder un manifeste (dépôt, SHA du commit, chemin, licence SPDX, date) sans stocker de copies.
- Ne pas collecter les noms ni les e-mails des auteurs.
- Ne redistribuer que des fichiers sous licence permissive, avec attribution. Ignorer les dépôts sans licence.
- Ne jamais publier les vrais secrets trouvés.

### À trancher

- Le rapport final compte-t-il comme une « publication » au sens de la politique GitHub ? À demander à la professeure.

### Paires CVE

- GitHub Advisory Database : CC-BY 4.0, attribution obligatoire. Les avis renvoient souvent aux commits de correction, mais pas toujours. Elle couvre des écosystèmes de paquets : il faut filtrer les corrections touchant des Dockerfiles ou des scripts shell, et 30 à 50 paires ne sont pas garanties.
- OSV.dev : GitHub Advisory, PyPI, Go et OSS-Fuzz en CC-BY 4.0 ; RustSec et Global Security Database en CC0. Chaque source garde sa licence.
- NVD : le NIST indique que ses publications sont dans le domaine public. Les conditions des identifiants CVE (MITRE) n'ont pas été vérifiées. Afficher la mention demandée par le NVD si l'API est utilisée. Limite : 5 requêtes par 30 secondes sans clé, 50 avec clé.
- Les commits de correction suivent la licence de leur dépôt.
