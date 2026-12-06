# Wijzigingen

## 0.1.0 — in ontwikkeling

### Training

- Valideert ISO, sluitertijd, diafragma, brandpuntsafstand, witbalans en ontwikkelwaarden vóór gebruik in het stijlmodel.
- Gebruikt f64 voor featuregemiddelden en varianties en sluit niet-eindige trainingsrijen uit. De regressie sorteert zonder een `partial_cmp().unwrap()` op mogelijk onvergelijkbare invoer.
- Beperkt voorvertoningsdecodering tijdens stijltraining tot vier parallelle taken. Onleesbare foto's worden gelogd en een stijl vereist minstens 20 bruikbare foto's.
- Kan compatibele modelbestanden valideren en kopiëren zonder een bestaande stijlnaam te overschrijven.

### Lightroom

- Splitst heartbeat, fotoselectie en jobverwerking. De plug-in vervangt bestanden via de Lightroom SDK en houdt tijdens de vervanging de vorige volledige status beschikbaar.
- Koppelt een eindstatus aan de ontvangstbevestiging uit Lightroom, inclusief de paden van bevestigde bewerkingen, overgeslagen en mislukte foto's.
- Voert ontwikkelbewerkingen uit in batches van 25. Bij verlopen schrijftoegang probeert de plug-in het één keer opnieuw. De foto krijgt het Lumora-trefwoord na toepassing van de instellingen.
- Controleert de Lumora-snapshot en het Lumora-trefwoord om dubbele Lumora-bewerkingen te beperken.
- Gebruikt afzonderlijke applicatie- en plug-inidentificatie, opslagmappen, presets en globale sneltoetsen.

### Vormgeving

- Bibliotheek met een zijpaneel voor filters, een atelier voor kleur en maskers, en een aparte werkruimte voor stijlmodellen.
- Eigen Lumora-icoon en een licht en donker thema. Eerder bewerkte foto's hebben één neutraal filter.

### Verificatie

- Regressietests toegevoegd voor ongeldige EXIF-metadata, ongeldige targets, 794 synthetische trainingsrijen, de aparte heartbeat en een eindbevestiging.
- De werkelijke RAW-verzameling en het Lightroom-schrijfpad moeten op een tijdelijke catalogus worden getest. Scèneherkenning, incrementeel leren, model-export, automatische hervatting na een herstart, handmatige pauze en volledige Nederlandse lokalisatie vallen buiten deze eerste wijziging.
