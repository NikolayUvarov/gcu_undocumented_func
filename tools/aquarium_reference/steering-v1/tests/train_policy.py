#!/usr/bin/env python3
"""Reproducible imitation learning from an owned bounded steering teacher."""
import json
from pathlib import Path
import sys
import hashlib
import numpy as np

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT/'src'))
from fish_policy import CpuPolicy


def teacher(x):
    desire = .85*x[:, :3] + .8*x[:, 6:9] + 1.25*x[:, 9:12] - .16*x[:, 3:6]
    speed = .45 + .35*x[:, 13:14] + .2*x[:, 12:13]
    return np.clip(desire, -1., 1.) * speed


def main():
    rng = np.random.default_rng(7332026)
    x = rng.uniform(-1, 1, (32768,16)).astype(np.float32)
    x[:,12:14] = rng.uniform(0,1,(len(x),2))
    y = teacher(x)
    weights = []
    for a,b in ((16,64),(64,64),(64,3)):
        weights.extend([(rng.standard_normal((a,b))*np.sqrt(2/a)).astype(np.float32), np.zeros(b,np.float32)])
    moments = [np.zeros_like(w) for w in weights]; velocities = [np.zeros_like(w) for w in weights]
    step=0
    for epoch in range(32):
        for indices in np.array_split(rng.permutation(len(x)), 64):
            a=x[indices]; target=y[indices];w0,b0,w1,b1,w2,b2=weights
            h0=np.maximum(a@w0+b0,0);h1=np.maximum(h0@w1+b1,0)
            error=(h1@w2+b2-target)* (2/(len(a)*3))
            g2=h1.T@error;gb2=error.sum(0)
            d1=(error@w2.T)*(h1>0);g1=h0.T@d1;gb1=d1.sum(0)
            d0=(d1@w1.T)*(h0>0);g0=a.T@d0;gb0=d0.sum(0)
            step+=1
            for w,m,v,g in zip(weights,moments,velocities,(g0,gb0,g1,gb1,g2,gb2)):
                m*=.9;m+=.1*g;v*=.999;v+=.001*g*g
                w-=.0015*(m/(1-.9**step))/(np.sqrt(v/(1-.999**step))+1e-8)
    dest=ROOT/'models/steering-v1.npz'
    np.savez(dest,**dict(zip(('w0','b0','w1','b1','w2','b2'),weights)))
    validation=np.random.default_rng(7332027).uniform(-1,1,(8192,16)).astype(np.float32)
    validation[:,12:14]=(validation[:,12:14]+1)/2
    delta=CpuPolicy().predict(validation)-teacher(validation)
    report={'version':1,'training':'imitation of owned steering rules; no external dataset',
            'seed':7332026,'validation_seed':7332027,'training_samples':len(x),
            'validation_samples':len(validation),'epochs':32,'features':16,'layers':[64,64,3],
            'validation_mse':float(np.mean(delta**2)),'validation_p99_abs':float(np.percentile(abs(delta),99)),
            'validation_max_abs':float(abs(delta).max()),'model_sha256':hashlib.sha256(dest.read_bytes()).hexdigest()}
    assert report['validation_mse']<.005,report
    dest.with_suffix('.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))

if __name__=='__main__': main()
