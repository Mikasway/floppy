# Floppy

Interface de jeu (Rust) pour consoles portables Anbernic H700, avec une variante RG DS+ (feature `nds`).

## Branches
- Base de toute PR : `console-build`. Jamais de push direct : toute modification passe par une PR.
- `main` est la branche par défaut et celle de publication : un push qui y touche `site/` ou `CHANGELOG.md` déploie le site (`pages.yml`), et les releases y sont créées (`publish-release.yml`). Ne pas la viser.

## Vérifier
La CI (`lint.yml`) ne lance que les trois lints, sur les PR et les pushes vers `main` : **aucun test**. Une CI verte ne prouve donc pas que les tests passent.

Il faut Rust 1.96 (`rust-toolchain.toml`) et [Task](https://taskfile.dev) ; sous Linux, aussi `pkg-config`, `libasound2-dev` et `libudev-dev`. Sans Task, lancer les commandes `cargo` écrites dans `taskfile.yml`.

- `task lint`, `task lint:device`, `task lint:nds` : clippy, tout avertissement est une erreur.
- `task build` : build de debug du workspace.
- `task test` : toute la suite, RG DS+ compris (`cargo-nextest` requis). Sans cœurs dans `vendor/` (`task core`, macOS seulement), des tests de cœurs passent sans rien vérifier.
- `task test:one FILTER=…` : tests filtrés, sans les features `romm` ni `nds`.
- `task test:card` : scripts shell livrés sur la carte.
- `task check` : tout d'un coup, mais il s'arrête à `fmt:check`, déjà rouge sur la base. Ne pas lancer `task fmt` : il reformaterait du code hors sujet.
- Sous Windows : `cargo test --workspace --exclude slot` (le crate `slot` se teste sous Linux ou sur console), prérequis dans le README, section « Développement ». Les lints `device` n'y compilent pas : la CI les couvre.

## Ne pas toucher sans demande explicite
- `.github/workflows/`, `.github/scripts/` : contrôle des PR, site et releases.
- Tags `v*`, branches `release-v*` et `cart-labels-*` : les pousser déclenche une publication ou un commit automatique.
- `tools/make-release.sh`, `crates/slot/src/update.rs` : noms, versions et SHA-256 que les consoles vérifient pour se mettre à jour.
- `card/System/launch_frontend.sh`, `crates/slot/src/update_trial.rs` : installation et retour arrière des mises à jour ; une erreur peut empêcher la console de démarrer.
- `crates/slot-achievements/vendor/` : rcheevos, embarqué sans modification.
- `cores/`, `tools/build-geolith.py` et les versions épinglées de `taskfile.yml` (`*_COMMIT`, `EXFATPROGS_*`) : code tiers épinglé, avec ses correctifs.
- `licenses/` : textes de licence livrés avec les releases.
- `art` : sous-module, il se modifie dans son propre dépôt.
- Format et emplacement des sauvegardes et états (`crates/slot-store/src/{ring,atomic}.rs`, `crates/slot/src/{persist,save_backup,save_shelter,rzip,link_state}.rs`) : une erreur perd les parties des joueurs.
- `crates/slot-ui/src/i18n_fr.rs` : généré ; modifier `locales/fr.po` puis lancer `python3 tools/i18n-fr.py`.

## Où lire la suite
- `README.md` : fonctions, traduction, développement, releases. `CHANGELOG.md` : versions de slot., le projet d'origine.
- `.handoff/HANDOFF.md` : historique et pièges seulement, à revérifier dans le code. Ses accords, commandes et prochains pas sont périmés : ne pas les suivre.
- `.claude/plans/` : plans des lots. `tools/LAB.md` : débogage sur console. `cores/ppsspp/README.md` : PPSSPP.
