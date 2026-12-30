import '../../../legacy/src/main.js'

const params = new URLSearchParams(location.search)
const world = params.get('world') || 'teven'
const veil = document.getElementById('veil')
// In still mode the first ready frame is a capture. Never blend the
// loading message into it, even when a screenshot is taken immediately.
if (params.has('still')) veil.style.transition = 'none'
if (['teven', 'fernwater', 'warrenview'].includes(world)) {
  const view = params.get('view')
  const image = world === 'teven' && ['canopy', 'terrace'].includes(view) ? view : world
  veil.style.backgroundImage = `linear-gradient(#0d1916a6, #0d1916c9), url("./stills/${image}.jpg")`
}

// Both the venue and the landscape construct the world menu after loading.
// Keep its native focus handling and the controls of each renderer intact.
if (!params.has('still')) {
  const observer = new MutationObserver(() => {
    const menu = document.getElementById('worlds')
    if (!menu) return
    observer.disconnect()
    const add = (text, href) => {
      const link = document.createElement('a')
      link.className = 'option'
      link.href = href
      link.textContent = text
      menu.append(link)
    }
    add('View in Rust', '../viewer.html?world=' + encodeURIComponent(world))
    add('Back to WURLD', '../')
  })
  observer.observe(document.getElementById('ui'), { childList: true })
}
