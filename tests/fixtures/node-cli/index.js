#!/usr/bin/env node
// Petit CLI Node (fixture) : affiche la plateforme et efface l'écran sous Windows.
import chalk from 'chalk';
import { execSync } from 'child_process';

if (process.platform === 'win32') {
  execSync('cls', { stdio: 'inherit' });
}
console.log(chalk.green('Hello from Node on ' + process.platform));
