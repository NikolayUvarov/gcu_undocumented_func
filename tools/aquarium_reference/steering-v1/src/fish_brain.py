"""Fixed-step fish agents with food memory, rest, social perception and neural steering."""
from collections import deque
import math
import time
import numpy as np

STEP = 1/30


class Fish:
    def __init__(self, school, index):
        self.school, self.index = school, index

    def at(self, t):
        return self.school.at(t)[self.index]

    @property
    def goals(self):
        return self.school.goals


class School:
    def __init__(self, count, policy, seed=None, starts=None, bounds=None, origin_time=0., mouth_offsets=None):
        self.count, self.policy = count, policy
        self.rng = np.random.default_rng(seed)
        self.low, self.high = (np.array(x, float) for x in (bounds or ((-2.3,-.1,-1.4),(2.3,1.15,1.4))))
        self.p = self.rng.uniform(self.low+.15,self.high-.15,(count,3))
        if starts is not None: self.p[:] = starts
        self.yaw = self.rng.uniform(-math.pi,math.pi,count)
        self.pitch=np.zeros(count);self.speed=np.zeros(count);self.e=np.zeros(count);self.phi=self.rng.uniform(0,math.tau,count)
        self.hunger=self.rng.uniform(.25,.8,count);self.energy=self.rng.uniform(.45,.95,count)
        self.boldness=self.rng.uniform(.65,1.2,count)
        self.mode=np.zeros(count,dtype=int);self.food=np.full(count,-1,dtype=int)
        self.target=self.p.copy();self.left=np.zeros(count);self.desire=np.zeros((count,3))
        self.food_sites=self.rng.uniform(self.low*.65,self.high*.65,(4,3))
        self.food_positions=np.clip(self.food_sites.copy(),self.low+.15,self.high-.15)
        self.food_live=np.ones(4,dtype=bool);self.food_age=np.zeros(4);self.food_cooldown=np.zeros(4)
        self.food_generation=np.zeros(4,dtype=int);self.food_history=deque(maxlen=720)
        self.mouth_offsets=np.full(count,.43) if mouth_offsets is None else np.asarray(mouth_offsets,float)
        self.home=self.p.copy();self.cam=self.p.copy();self.zoom=np.ones(count);self.lead=np.cos(self.yaw)
        self.n=-122;self.origin=float(origin_time);self.goals=0;self.eaten=0;self.decisions=0
        self.history=deque(maxlen=720);self.seconds=0.;self.features=np.zeros((count,16),np.float32)
        self.fish=[Fish(self,i) for i in range(count)]
        self.step()

    def decide(self):
        if not self.count:return
        for i in range(self.count):
            mode=2 if self.energy[i]<.22 or (self.mode[i]==2 and self.energy[i]<.7) else 1 if self.hunger[i]>.63 or (self.mode[i]==1 and self.hunger[i]>.28) else 0
            change=mode!=self.mode[i]
            self.mode[i]=mode
            if change or self.left[i]<=0 or np.linalg.norm(self.target[i]-self.p[i])<.22 or (mode==1 and (self.food[i]<0 or not self.food_live[self.food[i]])):
                self.goals+=1;self.left[i]=self.rng.uniform(4,10)
                if mode==1 and self.food_live.any():
                    distance=np.linalg.norm(self.food_positions-self.p[i],axis=1)
                    self.food[i]=int(np.argmin(np.where(self.food_live,distance,np.inf)))
                    self.target[i]=self.food_positions[self.food[i]]
                elif mode==2:
                    self.target[i]=self.home[i];self.food[i]=-1
                else:
                    self.target[i]=self.rng.uniform(self.low+.2,self.high-.2);self.food[i]=-1
            if mode==1:
                if self.food[i]<0 or not self.food_live[self.food[i]]:
                    self.left[i]=0.
                else:
                    self.target[i]=self.food_positions[self.food[i]]
        gap=self.target-self.p
        direction=gap/np.maximum(.3,np.linalg.norm(gap,axis=1,keepdims=True))
        offsets=self.p[:,None,:]-self.p[None,:,:]
        distance=np.linalg.norm(offsets,axis=2);np.fill_diagonal(distance,np.inf)
        separation=np.sum(offsets*np.maximum(0,1.25-distance)[:,:,None]/np.maximum(.08,distance)[:,:,None],axis=1)
        neighbours=distance<3.
        count=np.maximum(1,neighbours.sum(axis=1))[:,None]
        heading=np.column_stack((np.cos(self.yaw)*np.cos(self.pitch),np.sin(self.pitch),np.sin(self.yaw)*np.cos(self.pitch)))
        cohesion=-(offsets*neighbours[:,:,None]).sum(axis=1)/count
        alignment=neighbours@heading/count-heading
        social=separation*1.5+cohesion*.08+alignment*.12
        wall=np.maximum(0,.65-(self.p-self.low))-np.maximum(0,.65-(self.high-self.p))
        x=self.features
        x[:,:3]=direction;x[:,3:6]=heading*self.speed[:,None]
        x[:,6:9]=np.clip(social,-1,1);x[:,9:12]=np.clip(wall*2,-1,1)
        x[:,12]=self.hunger;x[:,13]=self.energy;x[:,14]=np.sin(self.phi);x[:,15]=self.boldness-1
        self.desire[:]=np.clip(self.policy.predict(x),-1,1)
        self.decisions+=1

    def step(self):
        start=time.perf_counter();dt=STEP
        self.left-=dt
        self.food_age[self.food_live]+=dt
        self.food_cooldown[~self.food_live]-=dt
        for slot in np.flatnonzero(~self.food_live & (self.food_cooldown<=0)):
            self.food_positions[slot]=np.clip(self.food_sites[slot]+self.rng.uniform([-.1,.15,-.1],[.1,.4,.1]),self.low+.1,self.high-.1)
            self.food_live[slot]=True;self.food_age[slot]=0.;self.food_generation[slot]+=1
        self.food_positions[self.food_live,1]=np.maximum(self.low[1]+.12,self.food_positions[self.food_live,1]-.009*dt)
        if self.n%3==0 or self.decisions==0:self.decide()
        gap=self.desire
        yaw=np.arctan2(gap[:,2],gap[:,0])
        swing=(yaw-self.yaw+math.pi)%math.tau-math.pi
        spin=np.clip(swing*1.8,-1.35,1.35)
        self.yaw=(self.yaw+spin*dt+math.pi)%math.tau-math.pi
        pitch=np.arctan2(gap[:,1],np.maximum(.1,np.linalg.norm(gap[:,(0,2)],axis=1)))
        self.pitch+=(np.clip(pitch,-.5,.5)-self.pitch)*dt*1.3
        effort=np.minimum(1.,np.linalg.norm(gap,axis=1))*(.35+.65*np.maximum(np.cos(swing),0)**2)
        effort*=np.where(self.mode==2,.28,1.)
        self.e+=(effort-self.e)*dt*1.8
        hz=.7+1.05*self.e;self.phi+=math.tau*hz*dt
        before=self.speed.copy()
        self.speed+=(2.1*self.e*(.3+.7*np.sin(self.phi-.9)**2)-2.2*self.speed**2-.6*self.speed)*dt
        heading=np.column_stack((np.cos(self.yaw)*np.cos(self.pitch),np.sin(self.pitch),np.sin(self.yaw)*np.cos(self.pitch)))
        self.p+=heading*self.speed[:,None]*dt
        # A bounded habitat is a collision surface, never a teleport to a new target.
        outside=(self.p<self.low)|(self.p>self.high)
        self.p=np.clip(self.p,self.low,self.high);self.speed[outside.any(axis=1)]*=.8
        mouths=self.p+heading*self.mouth_offsets[:,None]
        feeding=np.zeros(self.count,dtype=bool)
        for slot in np.flatnonzero(self.food_live):
            distance=np.linalg.norm(mouths-self.food_positions[slot],axis=1)
            eligible=(self.mode==1)&(self.food==slot)&(distance<.17)
            if eligible.any():
                fish=int(np.argmin(np.where(eligible,distance,np.inf)))
                feeding[fish]=True;self.food_live[slot]=False
                self.food_cooldown[slot]=self.rng.uniform(6,12);self.left[fish]=0.;self.eaten+=1
        self.hunger=np.clip(self.hunger+dt*.008-feeding*.48,0,1)
        resting=(self.mode==2)&(np.linalg.norm(self.target-self.p,axis=1)<.5)
        self.energy=np.clip(self.energy-dt*(.001+.007*self.e)+resting*dt*.07+feeding*.10,0,1)
        self.cam+=(self.p-self.cam)*dt/np.array([.55,.8,.9])
        self.lead+=(np.cos(self.yaw)-self.lead)*dt/.9
        self.zoom+=(1.34-.52*np.clip(self.speed/.75,0,1)-.22*np.clip((self.speed-.58)/.28,0,1)-self.zoom)*dt
        self.n+=1
        states=[dict(place=self.p[i].copy(),a=float(self.yaw[i]),th=float(self.pitch[i]),v=float(self.speed[i]),speed=float(self.speed[i]),
                     e=float(self.e[i]),phi=float(self.phi[i]),hz=float(hz[i]),spin=float(spin[i]),slowing=max(0.,float((before[i]-self.speed[i])/dt)),
                     cam_x=self.cam[i,0],cam_y=self.cam[i,1],cam_z=self.cam[i,2],lead=self.lead[i],zoom=self.zoom[i],section=1,
                     prey=self.target[i].copy(),food=-1.,mark=0,behavior=('explore','forage','rest')[self.mode[i]],hunger=float(self.hunger[i]),energy=float(self.energy[i])) for i in range(self.count)]
        items=tuple((int(self.food_generation[i]*4+i),self.food_positions[i].copy(),float(self.food_age[i]))
                    for i in np.flatnonzero(self.food_live))
        self.food_history.append((self.n,items))
        self.history.append((self.n,states));self.seconds+=time.perf_counter()-start

    def at(self,t):
        if not math.isfinite(t):raise ValueError('Fish time must be finite')
        n=math.floor((t-self.origin)/STEP+1e-6)
        if n-self.n>36000:raise ValueError('Fish simulation seek exceeds 20 minutes; create a new scene')
        while self.n<n:self.step()
        first=self.history[0][0]
        if n<first:raise ValueError('Fish history exceeds its bounded window')
        return self.history[n-first][1]

    def food_at(self,t):
        self.at(t)
        n=math.floor((t-self.origin)/STEP+1e-6)
        return self.food_history[n-self.food_history[0][0]][1]
