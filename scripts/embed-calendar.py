"""Embed the fixed pond and committed monthly layers for file:// hosts."""
from pathlib import Path
from io import BytesIO
import base64,json
from PIL import Image

OUT=Path(__file__).resolve().parent.parent/'assets/pond-calendar'
manifest=json.loads((OUT/'manifest.json').read_text())
buffer=BytesIO()
with Image.open(OUT/'foundation.png') as im:im.convert('RGB').save(buffer,'JPEG',quality=90,optimize=True)
inline={'foundation':'data:image/jpeg;base64,'+base64.b64encode(buffer.getvalue()).decode(),
        'months':['data:image/webp;base64,'+base64.b64encode((OUT/Path(m['image']).name).read_bytes()).decode() for m in manifest['months']]}
(OUT/'inline.js').write_text('window.POND_CALENDAR_IMAGES='+json.dumps(inline,separators=(',',':'))+';\n')
print('Embedded one permanent pond and twelve monthly decoration layers')
