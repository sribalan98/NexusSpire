## ADDED Requirements

### Requirement: Dry-Run-First File Categorization
The `organize_local_files` MCP tool SHALL default `dry_run` to `true` and preview every planned file move before modifying the filesystem.

#### Scenario: Preview Downloads organization
- **WHEN** a client calls `organize_local_files` with only `directory`
- **THEN** the server returns planned destination paths grouped into `Documents`, `Images`, `Videos`, `Audio`, `Archives`, `Installers`, `Code`, or `Other` with `moved: false`.

### Requirement: Non-Destructive File Moves
When `dry_run` is explicitly `false`, the server SHALL create destination category folders as needed and SHALL NOT overwrite existing destination files.

#### Scenario: Destination filename collision
- **WHEN** a file with the same name already exists in the target category subfolder
- **THEN** the server leaves the existing file untouched and reports `moved` status accurately.
