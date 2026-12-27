set -eu
v="$1"
for x in recover recoverrich recoverfast polyfinal;do
 src=$x
 mode=labels
 if [ "$x" = recoverrich ];then src=recover;mode=rich;fi
 for h in dev hold;do
  for g in text table;do
   ABLATION="$mode" lab5/$v/run runs/$src$h/$g/md lab5/outputs/$x$h/$g $v
  done
  echo "$v $x $h" "$(date -u)" 
 done
done
