// Write the manifest that installed apps read to find an update (tauri-plugin-updater's
// static JSON). tauri-action can generate one too, but its download links go through
// api.github.com, which allows only 60 anonymous requests per hour and IP address.
//
// Usage: node scripts/update-manifest.mjs <tag> <installer.exe> <output.json>
import { readFileSync, writeFileSync } from 'node:fs'
import { basename } from 'node:path'

const [tag, installer, output] = process.argv.slice(2)
if (!tag?.startsWith('v') || !installer || !output) {
  throw new Error('Usage: node scripts/update-manifest.mjs <tag> <installer.exe> <output.json>')
}

const repository = 'https://github.com/KtzeAbyss/Easy-Virtual-Display'
const manifest = {
  version: tag.slice(1),
  pub_date: new Date().toISOString(),
  platforms: {
    'windows-x86_64': {
      signature: readFileSync(`${installer}.sig`, 'utf8').trim(),
      url: `${repository}/releases/download/${tag}/${encodeURIComponent(basename(installer))}`
    }
  }
}

writeFileSync(output, `${JSON.stringify(manifest, null, 2)}\n`)
console.log(`Wrote ${output} for ${manifest.version}`)
