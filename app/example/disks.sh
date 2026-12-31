# An invented source: two disks. Create one of these files to see what happens:
#   refused    it says that the login is not accepted, and ends with 3
#   slow       it needs longer than its limit
#   no-two     nothing comes about the disk "two"
[ -e refused ] && exit 3
[ -e slow ] && sleep 5
echo "disk,name=one free=$(( $(date +%s) / 10 % 100 ))i,total=100i"
[ -e no-two ] || echo 'disk,name=two free=812i,total=1000i'
