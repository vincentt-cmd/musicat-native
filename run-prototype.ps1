# Starts the Musicat prototype build of Sonora against a Musicat project.
#   .\run-prototype.ps1          the production project named in Musicat Desktop's .env.local
#   .\run-prototype.ps1 -Local   the local stack (node local-backend/real-stack.mjs must be running)
# The prototype keeps its profile in %LOCALAPPDATA%\musicat-prototype, apart from an installed Sonora.
# In the sign-in dialog: server address "musicat", username = the account's email.
param([switch]$Local)
if ($Local) {
  $keys = Get-Content "$PSScriptRoot\..\musicat-lyrics-prototype\local-backend\.keys.json" -Raw | ConvertFrom-Json
  $env:MUSICAT_SUPABASE_URL = $keys.url
  $env:MUSICAT_SUPABASE_KEY = $keys.anonKey
} else {
  foreach ($line in Get-Content "$PSScriptRoot\..\musicat-liner-branding\.env.local") {
    if ($line -match '^VITE_MUSICAT_SUPABASE_URL=(.+)$') { $env:MUSICAT_SUPABASE_URL = $Matches[1].Trim() }
    if ($line -match '^VITE_MUSICAT_SUPABASE_KEY=(.+)$') { $env:MUSICAT_SUPABASE_KEY = $Matches[1].Trim() }
  }
}
Start-Process -FilePath "$PSScriptRoot\target\debug\sonora.exe"
