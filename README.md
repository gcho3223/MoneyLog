# MoneyLog

MoneyLog is a household ledger for recording spending and checking how much was spent. It runs on Windows and Mac.

## What it does

- Records the date, category, amount, and note for each account or card.
- Shows daily spending and the balance on the monthly screen.
- Shows monthly spending on Year Analysis as stacked bars and trend lines by category.
- Shows hobby and utility spending on their own screens.
- Imports a ledger JSON file.
- Saves ledger-yyyymmdd-hhmmss-OS.sqlite to the local backup folder and the Drive folder, and uses the newest file.

## Where data is saved

The ledger is saved in the `가계부/MoneyLog` folder on the desktop. Backups are in the `backups` folder inside it, and the same timestamped file is copied to the Drive folder when one is chosen. Default categories use fixed IDs, so Windows and Mac keep one row per default category. Adding, editing, or deleting a category in the app still syncs.

## Updates

Open **Update** in the left menu, then install the latest GitHub release. Windows uses the setup file, and Mac uses the disk image for that Mac. The ledger stays in the same folder. Versions before the Update button, and Mac builds before 1.0.3, still need one manual install of a newer file. After that, later versions can be installed from inside the app.

On Mac, copy `MoneyLog.app` out of the disk image before opening it. If macOS blocks the app, right-click `MoneyLog.app` and choose Open.
