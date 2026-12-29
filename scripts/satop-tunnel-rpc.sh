#!/bin/sh
# This script create a tunnel from bitcoin node to local port for testing only

echo "This script create a tunnel from bitcoin node to local port for testing only"
echo
echo "Insert the hostname of Bitcoin node (press Enter for default 'localhost'):"
read host
echo "Insert the SSH username (press Enter for default 'admin'):"
read user
echo "Insert the SSH port (press Enter for default '22'):"
read port

##defaults values
HOST=${host:-localhost}
SSH_USER=${user:-admin}
SSH_PORT=${port:-22}

##ports of the node: RPC, ZMQ rawblock, ZMQ rawtx, Electrum server
FORWARDS="-L 127.0.0.1:8332:localhost:8332 -L 127.0.0.1:28332:localhost:28332 -L 127.0.0.1:28333:localhost:28333 -L 127.0.0.1:50001:localhost:50001"

#
##uncomment to use ssh key file
#ssh -fN -i ~/.ssh/id_rsa -l $SSH_USER -p $SSH_PORT $FORWARDS $HOST
#
echo "Creating a secure Bitcoin tunnel listen in 127.0.0.1, ports 8332 (RPC), 28332 (ZMQ rawblock), 28333 (ZMQ rawtx), 50001 (Electrum)"
ssh -fN -l $SSH_USER -p $SSH_PORT $FORWARDS $HOST
