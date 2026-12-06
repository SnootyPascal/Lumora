# Lumora

**Local AI Photography Studio**

Your style. Your photos. Your machine.

Lumora verwerkt foto's lokaal en gebruikt Adobe Lightroom Classic om bewerkingen toe te passen. Deze broncode is een onafhankelijke fork van [Retoucan v0.2.1](https://github.com/joemalott/retoucan) van Joe Malott. Zie de [MIT-licentie](LICENSE) en het [wijzigingsoverzicht](CHANGELOG.md).

## Bouwen op Apple Silicon

Vereisten zijn Xcode Command Line Tools, Rust met target `aarch64-apple-darwin` en Bun. De eerste build downloadt de vastgelegde dependencies. Fotobewerking en stijltraining gebruiken daarna lokale bestanden en vereisen geen online dienst.

```sh
rustup target add aarch64-apple-darwin
bun install --frozen-lockfile
bun run check
cargo test --locked --manifest-path src-tauri/Cargo.toml
bun run tauri build --target aarch64-apple-darwin --bundles dmg
```

De ontwikkelversie start met `bun run tauri dev`. De releasebuild is geconfigureerd voor lokale ad-hoc ondertekening. Het bouwcommando schrijft de DMG bij succes in `src-tauri/target/aarch64-apple-darwin/release/bundle/dmg/`.

## Lightroom koppelen

1. Open Lumora en ga naar **Connect → Install plugin**.
2. Open in Lightroom Classic een tijdelijke testcatalogus met testfoto's. Herstart Lightroom na installatie van de plug-in.
3. Controleer in **Connect** of Lumora status van de plug-in en het pad van de testcatalogus ontvangt.
4. Gebruik **Styles → Import model…** om een Retoucan-modelbestand te kopiëren of train een stijl met minimaal 20 bewerkte, leesbare foto's.
5. Selecteer een kleine reeks foto's in Lightroom en start een testbewerking in Lumora. Controleer de teller, ontwikkelinstellingen, de snapshot **Before Lumora**, trefwoord **Lumora** en het ongedaan maken.

Retoucan-modellen staan normaal in `~/Library/Application Support/com.joemalott.retoucan/styles/`. Import accepteert versie 1 van het modelbestand. Lumora bewaart de kopie in `~/Library/Application Support/studio.lumora.photo/styles/`. Gelijke namen krijgen een volgnummer, zodat een bestaand Lumora-model behouden blijft. Nieuwe configuratie, wachtrij, trefwoorden, snapshots, preset-ID's en sneltoetsen zijn van Lumora zelf.

## Architectuur en diagnose

| Onderdeel | Verantwoordelijkheid |
| --- | --- |
| Svelte en Tauri | Fotoselectie, voortgang, previews en lokale desktopbediening |
| Rust | Leest de Lightroom-catalogus en foto's, berekent beeldkenmerken en draait het stijlmodel |
| Stijlmodel | Voorspelt ontwikkelinstellingen met ridge-regressie en k dichtstbijzijnde buren |
| Lightroom-plug-in | Past batches via Lightroom toe en schrijft voortgang en taakbevestigingen naar de lokale wachtrij |

De plug-in vernieuwt zijn heartbeat elke twee seconden. Fotoselectie en jobs hebben hun eigen loops. Een recente heartbeat kan dus geldig blijven als de fotoselectie vertraagd is. Tijdens het vervangen van een statusbestand blijft de vorige volledige versie beschikbaar. Een taak telt pas als bevestigd wanneer Lightroom een eindbericht heeft opgeslagen.

Voor lokale diagnose is er `lumora doctor`. De uitkomst kan lokale paden en een deel van het plug-inlogboek bevatten. Wachtrijbestanden blijven lokaal beschikbaar. Voor afgebroken actieve taken ontbreekt automatisch doorgaan na een herstart. Controleer in Lightroom welke foto's het Lumora-trefwoord hebben voordat je een volgende taak start.

De actuele Graphify-uitvoer staat in `graphify-out/`. Opnieuw opbouwen kan met:

```sh
graphify extract . --code-only --cargo
graphify cluster-only . --no-label
```
