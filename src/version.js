fetch('/VERSION')
  .then(response => {
    if (!response.ok) throw Error('Version unavailable')
    return response.text()
  })
  .then(version => {
    document.getElementById('version').textContent = 'v' + version.trim()
  })
  .catch(error => console.error(error))
