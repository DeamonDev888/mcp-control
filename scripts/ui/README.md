# Tester l'interface dans un vrai navigateur

Ces scripts lancent le moteur avec une configuration jetable, de faux serveurs MCP et un vrai
swarm-control dont les agents répondent par un faux CLI. Ils ne lisent ni votre configuration,
ni votre trousseau, ni vos comptes. Il faut Windows, Edge et Node 22 ou plus récent.

```powershell
cargo build --release -p mcp-control
# dans le dépôt swarm-control :
cargo build --release --bin swarm-control --example fake_cli

$env:SWARM_RELEASE = "<swarm-control>/target/release"
node scripts/ui/demo.js            # attendre « prêt », laisser tourner
```

Dans un second terminal :

```powershell
node scripts/ui/capture.js accueil.png "" open   # ouvre la session (une seule fois), puis capture
node scripts/ui/actions.js                       # actions courantes, avec leur durée
node scripts/ui/audit.js 1320,768,390            # mise en page et accessibilité par largeur
```

Le lien de session ne sert qu'une fois : `open` n'est à passer qu'à la première commande. Pour
arrêter, créez le fichier `mcc-demo-ui/stop` dans le dossier temporaire (arrêt automatique
après 30 minutes).
