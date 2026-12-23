"""What each part of the atlas is made of in the game, by its English name.

`tissue(name)` returns one of TISSUES, or None for a part that is left out:
hollow spaces, wrappings and layers that the game makes for itself.
"""
import re

# The numbers are those of Game/anatomy.rs.
TISSUES = ["air", "skin", "fat", "muscle", "tendon", "artery", "bone", "nerve", "spinal", "brain", "left eye", "right eye", "airway", "heart",
           "left lung", "right lung", "liver", "stomach", "spleen", "left kidney", "right kidney", "bowel", "bladder", "vein", "womb"]

RULES = [(t, re.compile(p)) for t, p in (
    (None, r"integument|^hair|compartment|conduit space|investing fascia|lacrimal lake|chest wall|anterior part of (left|right) knee|penis|testis|epididymis|cavity of (nose|pharynx)|faucial|genital system|wall of internal nose|gingiva|conjunctiva|cavernous part|pleura|peritone|segment of brain|ventricular system|platysma|^skin|nipple|areola|scrot|superficial fascia|hairs$|dura mater|subarachnoid|part of head$|subdivision of (mouth|laryngopharynx)|skeleton of mouth|process of organ|posterior part of pelvis|mesentery|mesoappendix|mesocolon"),
    ("heart", r"valve"),
    ("liver", r"biliary|hepatovenous segment"),
    ("nerve", r"nerve|nervous system"),
    ("brain", r"(lateral|third|fourth) ventricle"),
    ("tendon", r"intervertebral dis[ck]"),
    ("artery", r"arter|aort|celiac trunk|costocervical trunk|thyrocervical trunk|brachiocephalic trunk|palmar arch|plantar arch|pulmonary trunk|arcuate|digital branch|deltoid branch|carpal branch|perforating branch|(marginal|septal|circumflex|interventricular|conus|nodal) branch|branch of .*(carotid|coronary|iliac|subclavian|femoral|axillary)"),
    ("vein", r"vein|vena|venous|venule|(sagittal|transverse|sigmoid|straight|petrosal|cavernous|occipital|sphenoparietal|coronary) sinus|confluence of sinuses|tributary|portal|varicose"),
    ("spinal", r"spinal cord"),
    ("left eye", r"(eyeball|cornea|lens|iris|sclera|choroid|retina|ciliar|vitreous).*left|left (eyeball|cornea|lens|iris|sclera|choroid|retina|corona ciliaris|vitreous)|chamber of left eye"),
    ("right eye", r"(eyeball|cornea|lens|iris|sclera|choroid|retina|ciliar|vitreous).*right|right (eyeball|cornea|lens|iris|sclera|choroid|retina|corona ciliaris|vitreous)|chamber of right eye"),
    ("nerve", r"nerve|optic (tract|chiasm)|ganglion|plexus|sympathetic|vagus"),
    ("heart", r"heart|atrium|ventricle$|cavity of (left|right) ventricle|mitral|tricuspid|(aortic|pulmonary) valve|papillary|myocard|pericard|interventricular septum|atrial|auricle of (left|right) atri"),
    ("left lung", r"lobe of left lung|left lung|left .*(bronch|lingular)|lingular"),
    ("right lung", r"lobe of right lung|right lung|right .*bronch"),
    ("airway", r"trachea|bronch|larynx|laryngeal|cricoid|thyroid cartilage|aryten|corniculate|cuneiform cartilage|epiglott|conus elasticus|vocal|arytenoid|aryepiglott|crico-|vocalis"),
    ("bone", r"bone|vertebra|(^| )rib$|(^| )rib |phalanx|humerus|radius$|ulna$|scapula$|clavicle|femur|tibia$|fibula$|patella|talus|calcaneus|capitate|hamate|lunate|pisiform|scaphoid|trapezium|trapezoid|triquetral|sacrum|coccyx|^atlas$|^axis$|sternum|manubrium|xiphoid|maxilla|mandible|vomer|concha|tooth|basicranium|bony|hyoid bone|cuboid|cuneiform bone|navicular|sesamoid|side of bony pelvis|hip bone|ilium|ischium|pubis|zygomatic"),
    ("tendon", r"tendon|ligament|cartilage|disk|disc|raphe|membrane|meniscus|labrum|retinacul|aponeuro|fascia|tendinous|symphysis|nuchal|iliotibial|capsule of"),
    ("liver", r"liver|hepatic|gallbladder|cystic duct|bile duct"),
    ("stomach", r"stomach|esophag|pylor|gastric fundus"),
    ("spleen", r"spleen"),
    ("left kidney", r"left (kidney|adrenal|renal|ureter)|ureter.*left"),
    ("right kidney", r"right (kidney|adrenal|renal|ureter)|ureter.*right"),
    ("bowel", r"colon$|cecum|appendix|duoden|jejun|ileum|rectum|anal canal|intestin|pancrea|mesenter|sphincter of anus"),
    ("bladder", r"bladder|urethra|prostate|seminal|deferent|ejaculatory"),
    ("brain", r"gyrus|cereb|lobe$|brain|thalam|colliculus|callosum|commissure|fornix|amygdala|caudate nucleus|putamen|pallidus|hippocamp|internal capsule|insula|geniculate|stria|pons|medulla|habenula|pituitar|hypophys|pineal|matter|lobule|operculum|cuneus|decussation|circumventricular|septum pellucidum|fourth ventricle|third ventricle|lateral ventricle|peduncle|hypothal|mammillary|tegment|tectum|central canal|cingul|infundib|olfactory|epithalam|neuraxis|encephalon|tuber|limen|uncus|occipital|parietal|frontal|temporal|substantia|nucleus|chorda"),
)]
GLANDS = re.compile(r"gland|thymus|tonsil|lymph|lacrimal|\bduct\b|uvula|palate$|auricle|\bear\b|nasal")


def tissue(n):
    # Muscles are often named after the parts they join.
    if re.search(r"muscle|rectus (abdominis|femoris|capitis)|(superior|inferior|medial|lateral) (rectus|oblique)$|tensor fasciae latae|tongue|levator|tensor|hyoid$|occipitofront|temporoparietal", n) and not re.search(r"arter|vein|nerve|tendin", n):
        return "muscle"
    for t, r in RULES:
        if r.search(n):
            return t
    return "fat" if GLANDS.search(n) else "muscle"


# The atlas shares its plain names between many meshes, so the rarest name of
# a part is sometimes an odd one. These are the names people know.
NAMES = {
    "FJ3275": "left patella", "FJ3381": "right patella", "FJ3199": "ethmoid bone", "FJ1817": "midbrain", "FJ1770": "midbrain",
    "FJ1795": "pineal gland", "FJ1932": "abdominal aorta", "FJ1448": "linea alba ligament", "FJ2762": "uvular muscle", "FJ3139": "prostate",
    "FJ1768": "mammillary body of brain", "FJ1815": "mammillary body of brain", "FJ1459M": "left serratus anterior", "FJ1459": "right serratus anterior",
    "FJ3263": "left inferior concha", "FJ3369": "right inferior concha", "FJ3309": "occipital bone", "FJ1760": "hypothalamus", "FJ1808": "hypothalamus",
    "FJ3393": "sacrum", "FJ3153": "xiphoid", "FJ1769": "medulla oblongata of brain", "FJ1831": "medulla oblongata of brain", "FJ1775": "pons", "FJ1822": "pons",
    "FJ3289": "mandible", "FJ2770": "epiglottis", "FJ3288": "left hip bone", "FJ3152": "right hip bone",
}
