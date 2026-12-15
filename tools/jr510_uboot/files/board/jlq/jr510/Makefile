# SPDX-License-Identifier: GPL-2.0
# MIND Core's U-Boot for the POCO C40 (100005-MOB-0027).

obj-y += jr510.o mind_entry.o mind_usb.o mind_wcn.o mind_tee.o mind_rpmb.o

ifneq ($(wildcard $(srctree)/$(src)/rust_w7.prebuilt),)
obj-y += rust_w7.o
CFLAGS_mind_wcn.o += -DMIND_W7_BENCH
$(obj)/rust_w7.o: $(srctree)/$(src)/rust_w7.prebuilt
	cp $< $@
endif
obj-$(CONFIG_MIND_SD_TOUCH) += mind_touch.o
