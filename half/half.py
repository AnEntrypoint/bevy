import json,os,subprocess,sys
from PIL import Image
Image.MAX_IMAGE_PIXELS=None
os.makedirs('out',exist_ok=True); os.makedirs('in',exist_ok=True)
for at,key in json.load(open('half/want.json')).items():
    subprocess.run(['gh','release','download','media','-R','lanmower/junkers','-D','in','-p',key+'.*','--clobber'],check=True)
    f=[n for n in os.listdir('in') if n.startswith(key+'.')][0]
    im=Image.open('in/'+f).convert('RGBA'); w,h=im.size
    s=im.resize((w//2,h//2),Image.NEAREST)
    s.save('out/'+os.path.basename(at)+'.webp',quality=60,alpha_quality=100,exact=True,method=6)
    json.dump([w,h],open('out/'+os.path.basename(at)+'.json','w'))
    print(at,w,h,os.path.getsize('in/'+f),os.path.getsize('out/'+os.path.basename(at)+'.webp')); os.remove('in/'+f)
