//! 100005-MOB-0077: the unmasked reference for comparing with the glass.
extern crate alloc;
#[path = "../tools/panel_grid.rs"] mod grid;
use grid::{colour, draw, Probe, PAGES, STEP_MS, WHITE};

#[test]
fn native_border_and_all_labels_are_inside_the_surface() {
    for (w,h) in [(0,0),(1,1),(2,7),(319,320),(321,355),(480,480),(720,1650),(1650,720),(1081,2401)] {
        for page in 0..PAGES {
            let mut pixels = vec![0; w*h];
            let mut count = 0;
            draw(page, w, h, |x,y,c| {
                assert!(x<w && y<h);
                count+=1;
                pixels[y*w+x]=c;
            }, |x,y,s| {
                assert!(x>0 && x+s.len()*8<w && y>0 && y+16<h);
            });
            assert!(count>=w*h);
            if page<4 { assert!(pixels.iter().filter(|&&c| c==0).count()<=4*27*27); }
            for i in 0..w {
                for j in [0,h-1] { assert_eq!(pixels[j*w+i], WHITE); }
            }
            for j in 0..h {
                for i in [0,w-1] { assert_eq!(pixels[j*w+i], WHITE); }
            }
        }
    }
}

#[test]
fn calibration_lines_remain_visible_in_the_reference_even_under_the_camera() {
    let p = |page,x,y| colour(page,720,1650,x,y);
    for d in 0..96 {
        let frame = [0,4,8,12,16,24,32,40,48,64,80].contains(&d);
        for (x,y) in [(360,d),(d,825),(719-d,825),(360,1649-d)] {
            assert_eq!(p(0,x,y)!=0x081522,frame);
            assert!(p(3,x,y)>=0xdceaf4);
        }
    }
    for i in 2..96 {
        assert_eq!(p(1,355,i)!=0x081522,i%16==0 || i%64==1);
        assert_eq!(p(2,354,i)!=0x081522,i%8==4 || i%64==5);
        assert_eq!(p(2,i,354)!=0x081522,i%8==4 || i%64==5);
    }
    assert_eq!(p(3,360,96),0x081522);
    assert_eq!(p(1,720,0),0);
}

#[test]
fn tap_release_and_timeout_restore_the_desktop() {
    let mut g=Probe::new(100,true);
    assert!(g.touch(101,false));
    assert_eq!(g.page(100),Some(0));
    for n in 0..PAGES*2 { assert_eq!(g.page(100+STEP_MS*n),Some(n%PAGES)); }
    assert_eq!(g.page(100+STEP_MS*PAGES*2),None);
    assert!(!g.next(100+STEP_MS*PAGES*2));
    let mut g=Probe::new(0,false);
    for n in 1..=PAGES {
        let t=n*500;
        assert!(g.touch(t,true));
        assert!(g.touch(t+100,true));
        assert_eq!(g.touch(t+120,false),n<PAGES);
        if n<PAGES { assert_eq!(g.page(t+120),Some(n)); }
    }
    let mut g=Probe::new(0,false);
    assert!(g.next(10_500));
    assert_eq!(g.page(70_499),Some(2));
    assert_eq!(g.page(70_500),None);
}

#[test]
fn each_colour_pair_lights_the_whole_margin_once_in_exact_squares() {
    for (i,&pitch) in grid::PITCH.iter().enumerate() {
        let page=4+i*2;
        for (w,h) in [(720,1650),(1650,720),(401,877)] {
            let mut found=[false;6];
            for x in 1..w-1 {
                for y in 1..h-1 {
                    let a=colour(page,w,h,x,y);
                    let b=colour(page+1,w,h,x,y);
                    let even=(x/pitch+y/pitch)%2==0;
                    assert_eq!((a==0,b==0),(!even,even));
                    assert_eq!(a,colour(page,w,h,(x/pitch*pitch).max(1),(y/pitch*pitch).max(1)));
                    let id=grid::RGB_CMY.iter().position(|&p|p==(a|b)).unwrap();
                    found[id]=true;
                }
            }
            assert!(found.iter().all(|v|*v));
        }
        for q in [page,page+1] {
            for (j,&c) in grid::RGB_CMY.iter().enumerate() {
                assert_eq!(colour(q,720,1650,(2*j+q%2)*pitch+1,1),c);
            }
        }
    }
}
