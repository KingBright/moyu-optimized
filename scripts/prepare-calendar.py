"""Prepare a fixed autumn pond with calendar foliage in its ORIGINAL positions.

Do not reconstruct the shore from polygon cutouts or repeat decorative sprites.
The complete autumn painting supplies the continuous bank, rock faces, roots,
crevices and grasses. Only botanical colour/coverage changes across the year.
Requires Pillow, NumPy and OpenCV; normal builds only embed the authored images.
"""
from pathlib import Path
import json
import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / 'assets/pond-calendar'
SOURCE = OUT / 'source'
PREVIEW = ROOT / 'output/pond-calendar'
PREVIEW.mkdir(parents=True, exist_ok=True)
scene = json.loads((SOURCE / 'scene.json').read_text())
W, H = 1920, 1080
SEASONS = ['spring', 'summer', 'autumn', 'winter']
FILENAMES = {'spring': 'pond-runtime.png', 'summer': 'pond-summer-runtime.png',
             'autumn': 'pond-autumn-runtime.png', 'winter': 'pond-winter-runtime.png'}
# Jan..Dec: grass, shrub, canopy, flowers, moss, frost.
GROWTH = [
    [.24,.30,.025,.12,.55,.75], [.16,.17,.01,.045,.35,.45],
    [.30,.18,.04,.08,.40,.03], [1,.95,1,1,.90,0],
    [1,.96,.92,1,1,0], [1,1,1,.88,.95,0],
    [1,1,1,.82,.92,0], [1,1,1,.68,.90,0],
    [.90,.94,.96,.70,.88,0], [1,1,1,1,1,.02],
    [.48,.50,.35,.20,.55,.18], [.24,.30,.045,.12,.52,.62],
]
COLOURS = [[0,0,0,1],[0,0,0,1],[1,0,0,0],[1,0,0,0],[.80,.20,0,0],
           [0,1,0,0],[0,1,0,0],[0,.86,.14,0],[0,.30,.70,0],
           [0,0,1,0],[0,0,.60,.40],[0,0,0,1]]
CANOPIES = {
    'spring': [[.64,0],[1,0],[1,.61],[.92,.61],[.82,.55],[.82,.43],[.85,.33],[.73,.25],[.68,.18]],
    'summer': [[.64,0],[1,0],[1,.57],[.94,.57],[.83,.45],[.82,.3],[.72,.25],[.68,.17]],
    'autumn': [[.64,0],[1,0],[1,.61],[.93,.61],[.83,.48],[.82,.33],[.73,.25],[.68,.18]],
    'winter': [[.64,0],[1,0],[1,.49],[.94,.49],[.86,.32],[.74,.25],[.68,.18]],
}


def ramp(lo, hi, value):
    t = np.clip((value-lo)/(hi-lo), 0, 1)
    return t*t*(3-2*t)


def polygon(points, fill=255, size=None):
    width,height = size or (W,H)
    mask = Image.new('L', (width,height))
    ImageDraw.Draw(mask).polygon([(round(u*width),round(v*height)) for u,v in points], fill=fill)
    return np.asarray(mask).copy()


def feather(mask, sigma):
    return cv2.GaussianBlur(mask.astype(float), (0,0), sigma)


def bouquet_domain(season, size=None):
    # Keep entire petals/blades at the boundary, rather than slicing them at
    # the old shared polygon. Each original painting has its own arrangement.
    size = size or (W,H)
    scale = size[0]/W
    radius = round(8*scale)*2+1
    mask = Image.fromarray(polygon(CANOPIES[season],size=size)).filter(ImageFilter.MaxFilter(radius))
    return np.asarray(mask.filter(ImageFilter.GaussianBlur(.6*scale)),dtype='float32')/255


def bouquet_alpha(rgb, season):
    scale = rgb.shape[1]/W
    r,g,b = [rgb[:,:,i] for i in range(3)]
    warm = r-(g+b)*.5
    if season=='winter':
        petals = ramp(-58,-38,warm)*ramp(-60,-38,r-g)
    elif season=='autumn':
        petals = ramp(-20,-4,warm)*ramp(-30,-10,r-g)
    else:
        petals = ramp(-50,-32,warm)*ramp(-54,-30,r-g)
    petals *= ramp(65,100,np.maximum.reduce([r,g,b]))
    leaves = ramp(-6,14,r-b)*ramp(12,32,g-b)
    dark_leaves = leaves*(1-ramp(135,175,g))
    # Branches in deep shade are almost black. The old brightness cutoff
    # erased their connecting twigs and made complete groups look broken.
    branches = ramp(-8,3,r-g)*ramp(-5,5,r-b)*(1-ramp(105,142,np.maximum(r,g)))*ramp(2,12,np.maximum(r,g))
    seeds = (np.maximum.reduce([petals,dark_leaves,branches])>.45).astype('uint8')
    radius = round(15*scale)*2+1
    nearby = cv2.dilate(seeds,cv2.getStructuringElement(cv2.MORPH_ELLIPSE,(radius,radius)))
    # Bright yellow-green leaves survive too; proximity to painted branches
    # or flowers keeps isolated yellow-green water caustics transparent.
    cool_branches = ramp(-28,-10,r-g)*ramp(-45,-20,r-b)*(1-ramp(105,142,np.maximum.reduce([r,g,b])))*ramp(12,28,r)
    alpha = ramp(.025,.55,np.maximum.reduce([petals,dark_leaves,branches,leaves*nearby,cool_branches*nearby]))
    return alpha*bouquet_domain(season,(rgb.shape[1],rgb.shape[0]))


def native_mask(mask, size):
    return np.asarray(Image.fromarray(mask.astype('float32')).resize(size,Image.Resampling.BILINEAR))


def protected_light(rgb):
    """Soft diffuse light, protected highlights and unsharpened native grain."""
    rgb=rgb.astype('float32')
    luminance=rgb[:,:,0]*.299+rgb[:,:,1]*.587+rgb[:,:,2]*.114
    value=luminance/255
    excess=np.maximum(0,value-.48)
    target=np.minimum(value,.48)+excess/(1+1.9*excess)-ramp(.28,.75,value)*.018
    target=target*.95+.014
    rgb=rgb*(target*255/np.maximum(luminance,1))[:,:,None]
    # Retain the 4K source edges; soften colour/contrast instead of blurring
    # the painting or adding a crisp sharpening outline around every leaf.
    neutral=target*255
    return np.clip(rgb*.92+neutral[:,:,None]*.08,0,255)


def native_colour(source, low_rgb, low_source):
    """Apply the colour edit at native resolution, retaining original grain."""
    change=np.stack([np.asarray(Image.fromarray((low_rgb-low_source)[:,:,i].astype('float32')).resize(source.size,Image.Resampling.BICUBIC)) for i in range(3)],axis=2)
    return protected_light(np.asarray(source,dtype='float32')+change)


def leaf_dew(rgb, alpha, land):
    """Sparse small refractive beads, rooted on opaque green leaf interiors."""
    r,g,b=[rgb[:,:,i] for i in range(3)]
    leaves=(g-r>10)&(g-b>20)&(r-b>-3)&(alpha>.96)&(land>.9)&(g>65)&(g<185)
    inside=cv2.distanceTransform(leaves.astype('uint8'),cv2.DIST_L2,5)
    rng=np.random.default_rng(57015)
    height,width=alpha.shape
    points=[]
    for y in range(38,height-38,88):
        for x in range(38,width-38,88):
            px=x+int(rng.integers(-28,29));py=y+int(rng.integers(-28,29))
            if inside[py,px]<3.5 or rng.random()>.55:
                continue
            points.append((px,py,float(rng.uniform(2,3.5))))
    for x,y,radius in points:
        extent=round(radius+2)
        sy,sx=np.mgrid[-extent:extent+1,-extent:extent+1]
        q=np.sqrt((sx/radius)**2+(sy/(radius*.80))**2)
        bead=np.clip(1-(q-.82)/.18,0,1)
        region=rgb[y-extent:y+extent+1,x-extent:x+extent+1]
        rim=ramp(.66,.98,q)*bead
        region*=1-rim[:,:,None]*.10
        glint=np.exp(-((sx+radius*.30)**2+(sy+radius*.30)**2)/.72)*bead*.34
        focus=np.exp(-((sx-radius*.22)**2+(sy-radius*.22)**2)/1.2)*bead*.10
        shine=np.clip(glint+focus,0,.44)[:,:,None]
        region[:]=region*(1-shine)+np.array([185,200,185],dtype='float32')*shine
    return rgb


original = Image.open(ROOT / 'assets' / FILENAMES['autumn']).convert('RGB')
a = np.asarray(original.resize((W,H), Image.Resampling.LANCZOS)).astype(float)
r,g,b = [a[:,:,i] for i in range(3)]
yy,xx = np.mgrid[:H,:W]
# These polygons constrain water interactions. They NEVER draw the visible bank.
water = polygon(scene['water'])
for rock in scene['rocks']:
    water = np.minimum(water,255-polygon(rock))
dry = 255-water
shore = np.asarray(Image.fromarray(dry).filter(ImageFilter.MaxFilter(35)))/255
# Preserve each complete overhanging arrangement in its original location.
right = (xx>W*.64)&(yy<H*.62)&(xx+yy*.35>W*.70)
canopy = ((xx<W*.25)&(yy<H*.38)) | right
region = np.maximum(shore,right.astype(float))
green = ramp(-14,5,g-r)*ramp(0,16,r-b)*ramp(13,30,g-b)
warm = ramp(-12,9,r-g)*ramp(12,30,r-b)*ramp(40,85,r)
petal = ramp(145,205,np.maximum(r,g))*ramp(-30,0,r-g)*ramp(-4,13,r-b)
foliage = np.maximum.reduce([green,warm,petal])*region
# One continuous mask retains leaf tips, blade gaps and the original contact
# shadows. No rectangular patches, resized rocks or added clumps are used.
coverage = cv2.dilate((foliage>.28).astype('uint8'),np.ones((3,3),np.uint8)).astype(float)
coverage = np.maximum(coverage,foliage)

# The dormant underlayer retains the original rough, shaded undergrowth. Small
# plant groups are repaired locally; dense crowns become dim dry litter, without
# inventing broad smooth soil or changing any boulder silhouette.
leafmask = (coverage>.5).astype('uint8')*255
repaired = cv2.inpaint(a.astype('uint8'),leafmask,7,cv2.INPAINT_TELEA).astype(float)
_,labels,stats,_ = cv2.connectedComponentsWithStats(leafmask)
small = stats[:,cv2.CC_STAT_AREA][labels]<1500
luma = r*.299+g*.587+b*.114
dormant = np.stack([luma*.18+14,luma*.18+16,luma*.16+15],axis=2)
f = foliage*.96
base = a*(1-f[:,:,None])+dormant*f[:,:,None]
local = feather(small&(leafmask>0),1)
base = base*(1-local[:,:,None])+repaired*local[:,:,None]
# Use a coherent, SHARP clear-water crop from this same autumn painting.
# The low-frequency estimate supplies lighting only; the actual image pixels
# keep the original caustics, pebble edges and painted water texture.
quiet = a[320:1000,400:1100].copy()
qr,qg,qb = [quiet[:,:,i] for i in range(3)]
small_flora = (((qr-qg>18)&(qr-qb>26)&(qr>105))|((qr>175)&(qb>130)&(qr-qg>-22)&(qr-qg<36))).astype('uint8')*255
quiet = cv2.inpaint(quiet.astype('uint8'),cv2.dilate(small_flora,np.ones((3,3),np.uint8)),5,cv2.INPAINT_TELEA).astype(float)
texture = a.copy()
texture[:680,1220:1920] = quiet
known = ((g-r>8)&(b-r>2)&(bouquet_alpha(a,'autumn')<.12)).astype(float)
denominator = feather(known,80)
behind = texture.copy()
for channel in range(3):
    lighting = feather(a[:,:,channel]*known,80)/np.maximum(denominator,.00001)
    source_lighting = feather(texture[:,:,channel],80)
    behind[:,:,channel] = texture[:,:,channel]*np.clip(lighting/np.maximum(source_lighting,1),.45,1.65)
# The WHOLE hanging arrangement must be cleared, including the gaps between
# autumn leaves. A leaf-shaped repair mask would leave their dark silhouettes
# underneath spring flowers and winter blossoms.
corner_domain = np.maximum.reduce([bouquet_domain(season) for season in SEASONS])
overhang = feather(corner_domain,8)
protect_stone = (dry>0)&(xx<W*.70)&(yy<H*.30)
overhang *= 1-feather(protect_stone,1)
base = base*(1-overhang[:,:,None])+behind*overhang[:,:,None]
# Remove detached flowers/leaves already supplied by the independent drifter
# atlas. Their old paint must not remain red/orange all year under the fish.
drifter = np.zeros((H,W),np.uint8)
for item in json.loads((ROOT/'assets/drifting-flora.json').read_text())['autumn']:
    cv2.ellipse(drifter,(round(item['ix']*.75),round(item['iy']*.75)),
                (round(item['w']*.45+4),round(item['h']*.45+4)),0,0,360,255,-1)
detached = (np.maximum(warm,petal)>.35)&(region<.01)&(water>0)
drifter = np.maximum(drifter,cv2.dilate(detached.astype('uint8')*255,np.ones((5,5),np.uint8)))
drift_water = cv2.inpaint(a.astype('uint8'),drifter,7,cv2.INPAINT_TELEA).astype(float)
drifter = feather(drifter/255,1)*(water/255)*(1-overhang)
base = base*(1-drifter[:,:,None])+drift_water*drifter[:,:,None]
base = np.clip(base,0,255)
# Add the low-resolution edit to the untouched 4K original. Original stone and
# water brushwork keep their native detail instead of being down/upscaled.
# Keep signed colour differences in floating point: an 8-bit offset clips
# removals above 128 and leaves red autumn-leaf ghosts behind other bouquets.
delta = np.stack([np.asarray(Image.fromarray((base-a)[:,:,channel].astype('float32')).resize(original.size,Image.Resampling.BICUBIC)) for channel in range(3)],axis=2)
foundation = np.clip(np.asarray(original).astype(float)+delta,0,255).astype('uint8')
native_size=original.size
native_land=native_mask(dry/255,native_size)
corrected=protected_light(foundation)
foundation=np.clip(foundation*(1-native_land[:,:,None])+corrected*native_land[:,:,None],0,255).astype('uint8')
Image.fromarray(foundation).save(OUT/'foundation.png',optimize=True)
bed = Image.fromarray(foundation).convert('RGBA')
bed.convert('RGB').save(OUT/'bare-preview.jpg',quality=93)

# Derive edges from the actual 4K artwork, not a sharpened upscale of 1080p.
native_source=np.asarray(original,dtype='float32')
nr,ng,nb=[native_source[:,:,i] for i in range(3)]
native_region=native_mask(region,native_size)
native_green=ramp(-14,5,ng-nr)*ramp(0,16,nr-nb)*ramp(13,30,ng-nb)
native_warm=ramp(-12,9,nr-ng)*ramp(12,30,nr-nb)*ramp(40,85,nr)
native_petal=ramp(145,205,np.maximum(nr,ng))*ramp(-30,0,nr-ng)*ramp(-4,13,nr-nb)
native_foliage=np.maximum.reduce([native_green,native_warm,native_petal])*native_region
native_coverage=np.maximum(native_foliage,cv2.dilate((native_foliage>.28).astype('uint8'),np.ones((3,3),np.uint8)))

# Seasonal foliage retains the exact autumn silhouette and roots. Source
# flowers, snow and fine grass are added only in their original outer margins;
# other paintings must not introduce moss on a displaced boulder.
hsv = cv2.cvtColor(a.astype('uint8'),cv2.COLOR_RGB2HSV).astype(float)
flowering = petal*(1-green*.85)*ramp(90,155,b)
wood = ramp(-4,7,r-g)*ramp(3,14,r-b)*(1-ramp(85,140,np.maximum(r,g)))
variants = {'autumn': (protected_light(native_source),native_coverage)}
for season in ['spring','summer','winter']:
    hs = hsv.copy()
    if season in ['spring','summer']:
        # Broad low-saturation stone highlights are NOT flower petals. Retain
        # their mineral colour instead of painting them mint green or lilac.
        leaves = ramp(80,135,hsv[:,:,1])*(1-wood*.92)
        hue = (43 if season=='spring' else 49)+(hsv[:,:,0]-17)*.10
        hs[:,:,0] = hs[:,:,0]*(1-leaves)+hue*leaves
        hs[:,:,1] *= 1-leaves*(.10 if season=='spring' else .07)
        hs[:,:,2] *= 1-leaves*(.025 if season=='spring' else .07)
    else:
        hs[:,:,1] *= .26
        hs[:,:,2] = hs[:,:,2]*.82+10
    rgb = cv2.cvtColor(np.clip(hs,0,255).astype('uint8'),cv2.COLOR_HSV2RGB).astype(float)
    variants[season] = (native_colour(original,rgb,a),native_coverage)

# These native accents contain no rock/soil pixels and are never resized or
# repeated. Winter's fine frosted grass stays at the original image margins.
accents = {}
native_yy,native_xx=np.mgrid[:native_size[1],:native_size[0]]
for season,file in FILENAMES.items():
    rgb = np.asarray(Image.open(ROOT/'assets'/file).convert('RGB'),dtype='float32')
    ar,ag,ab = [rgb[:,:,i] for i in range(3)]
    white = ramp(165,215,np.minimum.reduce([ar,ag,ab]))*(1-ramp(40,75,np.maximum.reduce([ar,ag,ab])-np.minimum.reduce([ar,ag,ab])))
    outer = ((native_xx<native_size[0]*.20)&(native_yy>native_size[1]*.70))|((native_xx>native_size[0]*.82)&(native_yy>native_size[1]*.72))|((native_xx<native_size[0]*.38)&(native_yy<native_size[1]*.09))
    alpha = white*outer
    if season=='winter':
        blue = ramp(12,30,ab-ag)*ramp(12,30,ab-ar)*ramp(45,100,ar)
        alpha = np.maximum(alpha,blue*outer)
    if season=='autumn':
        alpha *= 0
    accents[season] = (protected_light(rgb),alpha)

# Extract the original WHOLE bouquet for each season. It is not a tiled accent.
bouquet_region = np.maximum.reduce([bouquet_domain(season,native_size) for season in SEASONS])
bouquets = {}
for season,file in FILENAMES.items():
    rgb = np.asarray(Image.open(ROOT/'assets'/file).convert('RGB'),dtype='float32')
    alpha = bouquet_alpha(rgb,season)
    bouquet = Image.fromarray(np.dstack([protected_light(rgb),alpha*255]).clip(0,255).astype('uint8'))
    bouquet.crop(bouquet.getbbox()).save(SOURCE/('bouquet-'+season+'.png'),optimize=True)
    bouquets[season] = bouquet

months = []
for m,(amounts,weights) in enumerate(zip(GROWTH,COLOURS)):
    grass,shrub,crown,flowers,moss,snow = amounts
    growth = np.where(canopy,crown,grass)
    growth = growth*(1-flowering)+flowers*flowering
    # Evergreen ground cover survives after the deciduous crown has gone.
    growth = growth*(1-green*.45)+moss*green*.45
    growth=native_mask(growth,native_size)
    premultiplied = np.zeros((native_size[1],native_size[0],3),dtype='float32')
    opacity = np.zeros((native_size[1],native_size[0]),dtype='float32')
    for season,weight in zip(SEASONS,weights):
        if weight<.002:
            continue
        pixels,alpha = variants[season]
        amount = growth
        contribution = alpha*amount*weight*(1-bouquet_region)
        premultiplied += pixels*contribution[:,:,None]
        opacity += contribution
    rgb = premultiplied/np.maximum(opacity[:,:,None],.0001)
    rgb = leaf_dew(rgb,opacity,native_land)
    layer = Image.fromarray(np.dstack([rgb,opacity*255]).clip(0,255).astype('uint8'))
    for season,weight in zip(SEASONS,weights):
        if weight<.002:
            continue
        pixels,alpha = accents[season]
        strength = (snow if season=='winter' else flowers)*weight
        detail = Image.fromarray(np.dstack([pixels,alpha*strength*255]).clip(0,255).astype('uint8'))
        layer.alpha_composite(detail)
    for season,weight in zip(SEASONS,weights):
        if weight<.002:
            continue
        bouquet = bouquets[season].copy()
        bouquet.putalpha(bouquet.getchannel('A').point(lambda v:round(v*weight)))
        layer.alpha_composite(bouquet)
    filename = f'plants-{m+1:02d}.webp'
    layer.save(OUT/filename,quality=96,method=4)
    composite = bed.copy()
    composite.alpha_composite(layer)
    if m in [3,6,9,11]:
        # Diagnostic only: final previews/thumbnails must also contain the
        # app's independent lotus layer (render-calendar-previews.cjs).
        composite.convert('RGB').save(PREVIEW/('month-'+f'{m+1:02d}'+'-plants-only.jpg'),quality=94)
    plant_growth = dict(zip(['grass','shrub','canopy','flowers','moss','snow'],amounts))
    plant_growth['lotus'] = [0,0,.06,.22,.55,.95,1,.90,.55,.30,.12,.03][m]
    plant_growth['bloom'] = [0,0,0,.02,.20,.60,1,.60,.10,0,0,0][m]
    months.append({'image':'assets/pond-calendar/'+filename,'growth':plant_growth})
manifest = {'width':2560,'height':1440,'water':scene['water'],'rocks':scene['rocks'],
            'foundation':'assets/pond-calendar/foundation.png','months':months,
            'source':FILENAMES['autumn'],'bouquets':FILENAMES,
            'plantResolution':list(native_size),'lighting':'soft diffuse light, protected highlights, native unsharpened 4K detail',
            'shore':'continuous original autumn painting; no stone or plant tiling',
            'purpose':'fixed autumn pond + real-calendar plant decoration'}
(OUT/'manifest.json').write_text(json.dumps(manifest,ensure_ascii=False,indent=2)+'\n')
(OUT/'manifest.js').write_text('window.POND_CALENDAR_ART='+json.dumps(manifest,separators=(',',':'))+';\n')
print('Calendar pond: original continuous autumn shore, fixed rocks, twelve plant layers')
