import glob,random,time,os,re
import numpy as np, soundfile as sf, soxr, sherpa_onnx
random.seed(1); np.random.seed(1)
sets={}
kn={}
for f in sorted(glob.glob("data/[fm]/**/*.wav",recursive=True)):
    m=re.match(r"(kn[mf]_\d+)_",os.path.basename(f))
    if m: kn.setdefault(m[1],[]).append(f)
en={}
for f in sorted(glob.glob("data/LibriSpeech/**/*.flac",recursive=True)):
    en.setdefault(os.path.basename(f).split("-")[0],[]).append(f)
def load(f):
    x,r=sf.read(f,dtype="float32")
    if x.ndim>1:x=x[:,0]
    if r!=16000:x=soxr.resample(x,r,16000)
    e=np.convolve(x*x,np.ones(800)/800,"same"); on=np.where(e>e.max()*0.01)[0]
    return x[on[0]:on[-1]]
for name,by in(("kannada",kn),("english",en)):
    by={s:random.sample(f,min(len(f),14)) for s,f in by.items() if len(f)>=9}
    sets[name]={s:[load(f) for f in fs] for s,fs in by.items()}
    print(name,len(by),"speakers")
allw=[w for by in sets.values() for ws in by.values() for w in ws]
def babble(n):
    x=np.zeros(n,"float32")
    for w in random.sample(allw,6): x+=np.resize(w,n)
    return x
def mix(x,noise,snr):
    return x+noise*np.sqrt((x*x).mean()/((noise*noise).mean()+1e-12)/10**(snr/10))
for m in sorted(glob.glob("models/*.onnx")):
    ex=sherpa_onnx.SpeakerEmbeddingExtractor(sherpa_onnx.SpeakerEmbeddingExtractorConfig(model=m,num_threads=1))
    def emb(x):
        s=ex.create_stream(); s.accept_waveform(16000,x); s.input_finished(); v=np.array(ex.compute(s)); return v/np.linalg.norm(v)
    t=time.time(); z=[emb(allw[i][:32000]) for i in range(20)]; print("\n==",os.path.basename(m),round((time.time()-t)*50),"ms for 2 s")
    for name,by in sets.items():
        who={s:np.mean([emb(w[:80000]) for w in ws[:3]],axis=0) for s,ws in by.items()}
        who={s:v/np.linalg.norm(v) for s,v in who.items()}
        for cond in("clean","babble10","white10"):
            for sec in(1.0,1.5,2.0,3.0):
                same,other=[],[]
                for s,ws in by.items():
                    for w in ws[3:]:
                        x=w[:int(sec*16000)]
                        if len(x)<sec*16000*.95: continue
                        if cond=="babble10": x=mix(x,babble(len(x)),10)
                        if cond=="white10": x=mix(x,np.random.randn(len(x)).astype("float32"),10)
                        v=emb(x.astype("float32"))
                        for o,u in who.items():(same if o==s else other).append(float(v@u))
                same,other=np.array(same),np.array(other)
                out=[]
                for far in(.1,.05,.01):
                    th=np.quantile(other,1-far); out.append(f"FAR{far:.0%}: miss {np.mean(same<th):.1%} at {th:.2f}")
                fixed=" ".join(f"{th}:{np.mean(same<th):.0%}/{np.mean(other>=th):.1%}" for th in(.2,.25,.3,.35,.4,.45,.5))
                print(f"{name} {cond} {sec}s n={len(same)}",*out,"| miss/pass",fixed)
