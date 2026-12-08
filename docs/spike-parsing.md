# Spike de parsing : Tree-sitter sur des fichiers réels

**Statut : Résultats du spike (à relire)**
**Date : 8 décembre 2026**

Ce spike mesure le comportement des grammaires Tree-sitter utilisées par ShellGuard (`tree-sitter-containerfile 0.9.2` et `tree-sitter-bash 0.25.1`, sur `tree-sitter 0.27.2`) sur des fichiers réels. Il répond au point ouvert de `docs/decisions.md` §1 : garder `tree-sitter-containerfile` ou passer à la solution de repli (parseur Dockerfile écrit à la main, Tree-sitter pour Bash uniquement).

Ce n'est pas du code de production. Le code du spike est dans `examples/spike_parse.rs` et `spike/`.

## 1. Échantillon

**Il s'agit d'un échantillon de 100 Dockerfiles et 100 scripts Bash, collecté pour ce spike. Ce n'est pas le corpus de benchmark d'EF-12 (~300 Dockerfiles, 500 scripts, 30–50 paires CVE), qui reste à constituer.** Les chiffres ci-dessous ne mesurent que le parsing ; ils ne disent rien de la précision ou du rappel des règles.

Collecte (`spike/collect.sh`) :

- API GitHub via `gh`, avec un seul jeton, en respectant les limites (pause de 7 s entre deux recherches de code, attente de la réinitialisation en cas de limite atteinte).
- Dépôts publics, non forkés, non archivés, sous licence permissive uniquement : MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, 0BSD, Unlicense. Tous les autres dépôts sont ignorés.
- Au plus 2 fichiers par dépôt et par type ; fichiers identiques (même blob) dédoublonnés ; fichiers vides, binaires, non UTF-8 ou de plus de 1 Mio exclus.
- Dockerfiles : noms `Dockerfile*`. La collecte cible d'abord des Dockerfiles avec heredoc (au moins 10), puis des Dockerfiles multi-stage (environ 20), puis des Dockerfiles quelconques. L'échantillon sur-représente donc volontairement ces deux cas.
- Scripts : extensions `.sh` et `.bash`, sans filtre sur le shebang (ils sont toujours analysés avec le parseur Bash, `docs/decisions.md` §3).
- Seul `spike/manifest.csv` est versionné (identifiant, type, dépôt, SHA du commit, chemin, licence SPDX, date de collecte). Les fichiers sont stockés dans `spike/corpus/` (ignoré par Git). `bash spike/collect.sh --from-manifest` les télécharge à nouveau aux mêmes commits.
- Aucun nom ni e-mail d'auteur n'est collecté. Aucun fichier n'est exécuté (EF-02).

Mesure (`cargo run --release --example spike_parse -- spike/corpus --csv spike/results.csv`) :

- Parcours du dossier avec la bibliothèque standard, sans suivre les liens symboliques, et parsing avec `shellguard::ast::parse`.
- Par fichier : taille, temps de parsing (appel complet à `parse`, création du parseur comprise, build `release`), `has_error`, nombre de nœuds `ERROR` et `MISSING`, ligne de la première erreur, contexte de l'erreur (types de nœuds et nom de l'instruction Dockerfile), heredoc, nombre de `FROM`, instructions avalées (voir §2).
- Heredoc, deux mesures : « texte » (une ligne d'instruction `RUN`, `COPY` ou `ADD` contient `<<MOT`, `<<-MOT` ou une variante entre guillemets) et « AST » (présence d'un nœud `heredoc_marker` pour Dockerfile, `heredoc_redirect` pour Bash). L'écart entre les deux montre les heredocs que la grammaire ne reconnaît pas.
- `spike/results.csv` contient uniquement ces métriques, indexées par identifiant du manifeste. Ni ce fichier ni ce document ne contiennent d'extrait des fichiers analysés.

## 2. Règle de décision (fixée avant les résultats)

Cette règle a été fixée avant la collecte et avant toute mesure.

**Erreur contenue.** Une erreur (nœud `ERROR` ou `MISSING`) est contenue si les instructions qui la suivent sont toujours parsées comme des nœuds d'instruction normaux (`*_instruction` sans ancêtre `ERROR`). Mesure : un scan textuel indépendant de Tree-sitter repère le début de chaque instruction (directives d'analyse, commentaires, lignes vides, continuations avec le caractère d'échappement actif, corps de heredoc). Une instruction est **avalée** si elle n'est pas parsée comme un nœud d'instruction normal et ne contient elle-même aucune erreur. On compte les fichiers qui ont au moins une instruction avalée.

**Règle.** On garde `tree-sitter-containerfile` si les deux conditions sont remplies :

1. au plus 5 % des Dockerfiles **sans heredoc** (mesure « texte ») ont un nœud `ERROR` ou `MISSING` ;
2. les erreurs sont contenues : au plus 5 % des Dockerfiles sans heredoc ont au moins une instruction avalée.

Sinon, on recommande la solution de repli. Les heredocs sont traités dans une section à part et ne décident pas seuls du résultat.

Note : la première version de la condition 2 n'acceptait aucune instruction avalée. Son seuil a été aligné sur celui de la condition 1 (5 %) avant toute mesure sur l'échantillon.

## 3. Résultats

Exécution du 8 décembre 2026, sur 100 Dockerfiles (`d001` à `d100`) et 100 scripts (`s001` à `s100`). Aucun fichier ignoré (0 lien symbolique, 0 binaire, 0 non UTF-8). `parse` n'a jamais renvoyé `None`.

### 3.1 Vue d'ensemble

| Grammaire | Fichiers | Avec erreur | % | Nœuds `ERROR` | Nœuds `MISSING` |
|---|---:|---:|---:|---:|---:|
| Dockerfile | 100 | 3 | 3,0 % | 114 | 0 |
| Bash | 100 | 5 | 5,0 % | 8 | 2 |
| Total | 200 | 8 | 4,0 % | 122 | 2 |

Composition de l'échantillon :

- Dockerfiles : 13 avec heredoc (mesure « texte »), 40 multi-stage (au moins 2 `FROM`). Les 13 Dockerfiles avec heredoc sont tous multi-stage. Taille moyenne : 1 961 octets.
- Noms des Dockerfiles : 39 `Dockerfile` exact, 61 avec un suffixe (versions, `-py…`, `.txt`, `.md`, `.org`, `.rest`, etc.).
- Scripts : 100 en `.sh`, aucun en `.bash` (la cible a été atteinte avant les requêtes `.bash`). Première ligne : 48 `#!/bin/bash`, 32 `#!/usr/bin/env bash`, 2 `#!/bin/env bash`, 9 `#!/bin/sh`, 9 sans shebang. Taille moyenne : 4 758 octets.

### 3.2 Temps de parsing

Machine de développement à 4 cœurs, chargée (charge moyenne autour de 3). Les temps varient d'une exécution à l'autre ; voici l'étendue sur 5 exécutions (`spike/results.csv` contient les mesures de l'une d'elles) :

| Grammaire | p50 | max |
|---|---|---|
| Dockerfile | 0,35 à 0,74 ms | 10 à 32 ms |
| Bash | 1,3 à 3,0 ms | 28 à 59 ms |

Le maximum Bash correspond au plus gros script (`s005`, 33 Ko). Le parsing n'est pas un sujet de performance pour ShellGuard.

### 3.3 Application de la règle de décision

| Condition | Mesure | Seuil | Résultat |
|---|---|---|---|
| 1. Dockerfiles sans heredoc avec erreur | 2 sur 87 (2,3 %) | ≤ 5 % | remplie |
| 2. Dockerfiles sans heredoc avec au moins une instruction avalée | 1 sur 87 (1,1 %) | ≤ 5 % | remplie |

Les deux conditions sont remplies. De plus, les deux fichiers en cause (`d028` et `d049`) ne sont pas des Dockerfiles : ce sont des documents Markdown nommés `Dockerfile.md`, retenus parce que leur nom correspond à `Dockerfile*`. Ils contiennent 113 des 114 nœuds `ERROR`. Sans eux, 0 des 85 Dockerfiles sans heredoc a une erreur ou une instruction avalée.

Contrôle du scan textuel : sur les 97 Dockerfiles sans erreur, le scan textuel et l'AST trouvent exactement les mêmes débuts d'instruction (0 désaccord). Sur l'ensemble, 1 819 instructions sont trouvées par le scan textuel et 1 817 par l'AST ; les 2 manquantes sont dans `d028` (Markdown).

### 3.4 Heredocs

- 13 Dockerfiles avec heredoc (mesure « texte ») ; les 13 ont un nœud `heredoc_marker`. Aucun nœud `heredoc_marker` sans heredoc détecté par le texte.
- 1 de ces 13 fichiers a une erreur (`d001`, 1 nœud `ERROR` dans un `run_instruction`, 0 instruction avalée). Elle ne vient pas du heredoc : voir §4.
- Bash : 14 scripts contiennent un heredoc ; les 14 ont un nœud `heredoc_redirect`.

Ces chiffres montrent que la grammaire reconnaît la syntaxe des heredocs de cet échantillon. Ils ne valident pas la prise en charge des heredocs par ShellGuard : ils restent une limite connue (cahier des charges, « Could Have » sous réserve de tests spécifiques).

## 4. Principaux motifs d'erreur

Contexte = nom de l'instruction Dockerfile qui contient l'erreur (ou « hors instruction ») et types de nœuds (parent > nœud d'erreur). Chaque cause a été reproduite sur un petit fichier écrit à la main, hors corpus.

### Dockerfile

| Fichier | Nœuds | Contexte de la première erreur | Cause |
|---|---:|---|---|
| `d028` | 77 `ERROR` | hors instruction : `source_file > ERROR(shell_command)` | Fichier Markdown nommé `Dockerfile.md` |
| `d049` | 36 `ERROR` | hors instruction : `source_file > ERROR(\`)` | Fichier Markdown nommé `Dockerfile.md` |
| `d001` | 1 `ERROR` | `RUN` : `run_instruction > ERROR` (nœud vide) | Continuation `\` collée à la valeur d'une option `--mount` (sans espace avant), suivie d'une autre option `--mount` |

Pour `d001`, un `\` collé à un mot dans une commande ordinaire est bien parsé ; l'erreur ne se produit qu'entre deux options `--mount`. L'erreur reste contenue : les instructions suivantes sont parsées normalement.

### Bash

| Fichier | Nœuds | Contexte | Cause |
|---|---:|---|---|
| `s053` | 2 `ERROR` | `array > ERROR($)` | Syntaxe zsh (découpage de mots propre à zsh) dans un script compatible bash et zsh |
| `s059` | 3 `ERROR`, 1 `MISSING` | `(root) > ERROR(comment)` | Syntaxe zsh (drapeaux d'expansion, indices de tableau zsh) dans un script compatible bash et zsh ; la racine de l'arbre est elle-même un nœud `ERROR` |
| `s035` | 1 `ERROR` | `file_redirect > ERROR(>)` | Redirection en lecture-écriture `<>` avec un numéro de descripteur : non reconnue par `tree-sitter-bash 0.25.1` |
| `s051` | 1 `MISSING` | `expansion > MISSING(})` | Extraction de sous-chaîne dont le décalage est lui-même une expansion `$var` : non reconnue (un décalage sans `$` est bien parsé) |
| `s038` | 2 `ERROR` | `program > ERROR(ERROR)` | Fichier qui se termine par une continuation `\` (commande incomplète) |

Sur 5 scripts en erreur : 2 relèvent de zsh (hors périmètre), 1 est incomplet, 2 sont des lacunes de la grammaire Bash sur du Bash valide.

## 5. Cas limites observés

- **Noms `Dockerfile*` trop larges.** La règle de `docs/decisions.md` §3 retient aussi des documents (`Dockerfile.md`). En revanche, les `Dockerfile.txt` (5), `Dockerfile.org` et `Dockerfile.rest` de l'échantillon sont de vrais Dockerfiles, parsés sans erreur.
- **Grammaire permissive.** Hors corpus, un tableau JSON mal fermé (`CMD`/`RUN` en forme exec) est parsé sans aucun nœud `ERROR` ni `MISSING`. L'absence de nœud `ERROR` ne prouve donc pas que le parsing correspond à ce que fait Docker.
- **Fins de ligne CRLF** : 1 Dockerfile (`d095`), parsé sans erreur. Aucun BOM. Aucune directive `# escape=` à accent grave dans l'échantillon (comportement vérifié seulement hors corpus).
- **Instructions en minuscules** : seulement dans `d028` (Markdown).
- **Instructions imbriquées** : la grammaire crée un nœud d'instruction dans `ONBUILD` et pour le `CMD` d'un `HEALTHCHECK`. Tout comptage d'instructions doit se limiter aux enfants de `source_file`.
- **Scripts `.sh` sans shebang ou en `#!/bin/sh`** (18 sur 100) : parsés en Bash comme prévu (§3 des décisions). 17 sont sans erreur ; l'exception est `s059` (sans shebang, syntaxe zsh).
- **Scripts bash/zsh** : `s053` a un shebang `#!/bin/bash` et `s059` n'en a pas ; aucun n'a de shebang zsh, donc la règle « shebang zsh → limite SYNTAXE » ne les détecte pas. Ils ne sont repérés que par leurs nœuds `ERROR`.

## 6. Limites du spike

- Échantillon petit (100 + 100), et non le corpus d'EF-12 : les pourcentages ont une forte incertitude (un fichier = 1 point).
- Biais de collecte : ordre de pertinence de la recherche de code GitHub, sur-représentation voulue des heredocs et des multi-stage, au plus 2 fichiers par dépôt, aucun script `.bash`.
- Le scan textuel est une heuristique ; il concorde avec l'AST sur tous les Dockerfiles sans erreur, mais il n'est pas un parseur.
- Le spike mesure le parsing seulement, au niveau des instructions. Il ne vérifie pas le détail de l'arbre à l'intérieur d'une instruction.
- Les temps viennent d'une machine chargée.

## 7. Recommandation

**Garder `tree-sitter-containerfile`.** Les deux conditions fixées avant la mesure sont remplies, et les seules erreurs sur des Dockerfiles sans heredoc viennent de fichiers qui ne sont pas des Dockerfiles. La solution de repli (parseur Dockerfile écrit à la main) n'est pas justifiée. Elle aurait aussi demandé de modifier EF-03, qui prévoit le parsing des Dockerfiles via Tree-sitter.

Garder aussi `tree-sitter-bash` (la solution de repli le garde de toute façon). Ses erreurs sur l'échantillon sont rares et localisées.

Points à traiter dans la suite, sans changer ce qui est décidé :

1. **Heredocs** : rester une limite connue tant que des tests spécifiques ne valident pas leur analyse, même si la grammaire les reconnaît.
2. **`Dockerfile*`** : proposer à l'équipe d'ajouter à `docs/decisions.md` §3 un point « À trancher » sur les fichiers de documentation (`Dockerfile.md`). Rien n'est implémenté ici.
3. **Ne pas se fier à `has_error` seul** : la grammaire Dockerfile est permissive. Les règles doivent vérifier la forme des nœuds qu'elles lisent.
4. **Fichiers dont la racine est un nœud `ERROR`** (`s059`) : « exécuter les règles sur les parties valides » ne donne presque rien. Prévoir que la limite SYNTAXE l'indique clairement.
5. **Lacunes des grammaires** (`--mount` avec `\` collé, redirection `<>`, décalage `$var` dans une sous-chaîne) : à ajouter comme cas de test quand le parsing sera branché aux règles, et éventuellement à signaler en amont.
