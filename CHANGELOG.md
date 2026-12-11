# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.9](https://github.com/coko7/latuicon/compare/v0.1.8...v0.1.9) - 2026-12-11

### Added

- *(search)* rank results by match quality ([#26](https://github.com/coko7/latuicon/pull/26))
- *(emoji)* match ASCII emoticons like :D ([#25](https://github.com/coko7/latuicon/pull/25))
- *(emoji)* search emoji by keywords from rofimoji ([#24](https://github.com/coko7/latuicon/pull/24))

## [0.1.8](https://github.com/coko7/latuicon/compare/v0.1.7...v0.1.8) - 2026-11-05

### Added

- *(tabs)* order "All" tab results by configured tab order ([#23](https://github.com/coko7/latuicon/pull/23))

### Fixed

- *(render)* repaint list rows to clear stale glyphs ([#21](https://github.com/coko7/latuicon/pull/21))

## [0.1.7](https://github.com/coko7/latuicon/compare/v0.1.6...v0.1.7) - 2026-09-22

### Added

- *(kaomoji)* add support for custom kaomoji file ([#20](https://github.com/coko7/latuicon/pull/20))
- *(cli)* rename --tab to --default-tab, add -T short flag for tabs
- *(cli)* add version flag to CLI help

### Other

- *(icons)* update Nerd Font glyphnames to v3.5.1 (2026-08-21 13:56:47) ([#19](https://github.com/coko7/latuicon/pull/19))
- update config examples in README
- center README title because it triggered @Mjoyufull

## [0.1.6](https://github.com/coko7/latuicon/compare/v0.1.5...v0.1.6) - 2026-08-29

### Added

- *(tabs)* allow disabling tabs by omitting them from tab list ([#17](https://github.com/coko7/latuicon/pull/17))
- *(tab-order)* add configurable tab ordering ([#16](https://github.com/coko7/latuicon/pull/16))
- *(search)* add configurable search mode (fuzzy vs simple) ([#15](https://github.com/coko7/latuicon/pull/15))

## [0.1.5](https://github.com/coko7/latuicon/compare/v0.1.4...v0.1.5) - 2026-08-27

### Added

- add support for persistent file config ([#12](https://github.com/coko7/latuicon/pull/12))

### Other

- update README

## [0.1.4](https://github.com/coko7/latuicon/compare/v0.1.3...v0.1.4) - 2026-07-31

### Added

- *(cli)* add --tab flag and LATUICON_TAB env var for startup tab selection ([#8](https://github.com/coko7/latuicon/pull/8))

## [0.1.3](https://github.com/coko7/latuicon/compare/v0.1.2...v0.1.3) - 2026-07-28

### Other

- add nixflake ([#6](https://github.com/coko7/latuicon/pull/6))

## [0.1.2](https://github.com/coko7/latuicon/compare/v0.1.1...v0.1.2) - 2026-07-20

### Other

- add lockfile
- update README to mention AUR package

## [0.1.1](https://github.com/coko7/latuicon/compare/v0.1.0...v0.1.1) - 2026-07-03

### Added

- *(icon-picker)* add "All" tab combining all icon sources

### Other

- setup release-plz workflow for automated releases
- *(readme)* add badges for crates, license, language, and ci
