# Flies the Cessna's handbook figures with the program already built, two at a time, and prints the lines that matter.
E=target/flight/debug/examples/handbook.exe; T=$TEMP/hb; mkdir -p $T
fly() { $E $1 > $T/$1.txt 2>&1; }
fly ground & fly climb & wait; fly cruise & fly glide & wait; fly takeoff & fly stall & wait
grep -hE "^(full power on|ground roll|mean climb|climbing|level|gliding|flaps)|engine 0:|AFR" $T/{ground,takeoff,climb,cruise,glide,stall}.txt | sed -E 's/.*(AFR=[0-9.]{4}).*/  \1/' | cut -c1-230
