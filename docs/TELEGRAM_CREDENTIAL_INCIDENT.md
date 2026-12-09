# Telegram credential incident

Date: 2026-12-07

Status: contained locally; credential rotation and history cleanup require owner action.

## Finding

Commit `14fbc77` added non-empty Telegram application credential values to the
tracked `.env.example` file. The current branch has not been pushed remotely.
Commit `94b7cc0` sanitized the working-tree template. The application no
longer reads repository-root `.env` files; any local `.env` remains ignored only
as a defensive measure. The exposed values remain reachable in local Git
history until that history is explicitly cleaned.

The values are not repeated in this document, logs, command output, or reports.

## Containment checks

The following checks were performed without displaying credential material:

- `.env` is not tracked and is ignored by the repository.
- The current tree no longer uses a tracked `.env.example` configuration file.
- The affected credential material was found in local reachable history only at
  `14fbc77`.
- No matching material was found in the current generated `target` or desktop
  distribution artifacts.
- No matching material was found in the scanned repository logs and text files.

Live Telegram authorization and remote publication remain blocked until the
application credentials have been revoked or replaced and the owner has
reviewed the local history cleanup.

## Rotation and revocation

Use Telegram's official application-management surface at
[my.telegram.org](https://my.telegram.org/auth?to=apps). Telegram's official
[API ID documentation](https://core.telegram.org/api/obtaining_api_id) directs
application owners to `my.telegram.org` to manage API applications and obtain
the API ID and hash. The official material does not document a separate hash
rotation button. The owner should use the official revoke/delete control shown
for the affected application, or delete and recreate the application there if
that is the available official control, then provision replacement values only
through the protected build environment using `WALLE_TELEGRAM_API_ID` and
`WALLE_TELEGRAM_API_HASH`.

Telegram's [API terms](https://core.telegram.org/api/terms) also require the
application owner to protect API credentials and use the API in accordance
with its privacy and security requirements.

## Safe history cleanup procedure

No history rewrite has been performed. Explicit owner approval is required
before executing any rewrite.

1. Revoke or replace the exposed application credentials through the official
   Telegram application-management surface.
2. Create a recoverable local backup of all refs, for example with a Git bundle,
   and store it outside the working tree with restricted permissions.
3. Confirm the working tree is clean and create a sanitized replacement state
   from the current branch.
4. Use the reviewed `git filter-repo` procedure to remove the secret-bearing
   `.env.example` content from every local ref, or otherwise rewrite the
   affected commit while preserving the intended source changes. Do not run an
   unreviewed history-rewrite command.
5. Run the secret guard and a non-disclosing scan across all refs. Confirm that
   no credential values remain in Git objects, build outputs, or logs.
6. Have the owner review the rewritten history and only then decide whether a
   remote may be created or pushed.

If the repository is ever published before cleanup, credential rotation is
mandatory and remote object removal must be coordinated with the hosting
provider; remote cleanup cannot be assumed from a local rewrite.

## Regression prevention

`scripts/check-no-secrets.sh` verifies that environment files are not tracked
and that obvious non-placeholder Telegram assignments are absent from tracked
source. CI runs this guard before the build and test gates. It intentionally
reports only generic findings and never prints secret values.
