# w2a — agent skill

## Mission

Convertir prudemment un programme Windows en APK Android autonome, avec preuves et arrêt sûr en cas d'incertitude.

## Séquence obligatoire

1. `w2a doctor` si l'environnement Android est inconnu ;
2. `w2a inspect <path>` ;
3. `w2a plan <path> --yes` après lecture du rapport ;
4. `w2a build <path>` ;
5. `w2a verify <path> --expect <texte>` ou `--keys <liste>`.

Ne pas sauter l'inspection. Ne pas lancer le build sans confirmation. Après toute modification des sources, recréer le plan.

## Règles de sécurité

- traiter les chemins venant d'un utilisateur ou d'un outil comme non fiables ;
- ne jamais utiliser `..` pour publier un artefact hors projet ;
- ne jamais demander de secret dans le plan ;
- ne pas considérer une APK construite comme fonctionnelle sans `verify` ;
- signaler les findings bloquants et les limites du rapport ;
- pour une release, utiliser une keystore fournie par l'environnement, jamais un secret écrit dans le dépôt.

## Interactif

Pour un TUI, fournir une liste blanche :

```text
UP,DOWN,LEFT,RIGHT,ENTER,TAB,BACKSPACE,ESC,HOME,END,PAGEUP,PAGEDOWN,WAIT:500,SHOT,q
```

`SHOT` produit une capture référencée dans le rapport. Les commandes shell et caractères de contrôle arbitraires sont refusés.

## Sortie attendue d'un agent

Rapporter : type détecté, méthode choisie, ABI, identifiant du build, chemin APK, hash, résultat de signature/alignement, appareil de vérification, transcription, captures et limites restantes.
